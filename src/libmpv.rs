//! Minimal libmpv client API v2. Each session owns its handles on the playback
//! worker. Keep the module loaded because mpv may still have background threads.
use anyhow::{Context, Result, bail, ensure};
use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::Path,
    process::Command,
    ptr,
    sync::OnceLock,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

type Handle = *mut c_void;
#[repr(C)]
struct Event {
    id: c_int,
    error: c_int,
    userdata: u64,
    data: *const c_void,
}
#[repr(C)]
struct Message {
    count: c_int,
    args: *const *const c_char,
}

#[repr(C)]
struct Property {
    name: *const c_char,
    format: c_int,
    data: *const c_void,
}
const MPV_FORMAT_DOUBLE: c_int = 5;

// Keep each export name and its exact C function signature together.
macro_rules! api {
    ($($field:ident: $ty:ty = $name:literal),+ $(,)?) => {
        pub struct Api { $( $field: $ty, )+ }
        impl Api {
            unsafe fn resolve(module: windows_sys::Win32::Foundation::HMODULE) -> Result<Self> {
                unsafe {
                    Ok(Self { $(
                        $field: {
                            let addr = GetProcAddress(module, concat!($name, "\0").as_ptr())
                                .context(concat!("Missing ", $name))?;
                            std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(addr)
                        }
                    ),+ })
                }
            }
        }
    };
}

api! {
    version: unsafe extern "C" fn() -> u32 = "mpv_client_api_version",
    observe: unsafe extern "C" fn(Handle, u64, *const c_char, c_int) -> c_int = "mpv_observe_property",
    create: unsafe extern "C" fn() -> Handle = "mpv_create",
    init: unsafe extern "C" fn(Handle) -> c_int = "mpv_initialize",
    destroy: unsafe extern "C" fn(Handle) = "mpv_terminate_destroy",
    option: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int = "mpv_set_option_string",
    command: unsafe extern "C" fn(Handle, *const *const c_char) -> c_int = "mpv_command",
    wait: unsafe extern "C" fn(Handle, f64) -> *const Event = "mpv_wait_event",
    error: unsafe extern "C" fn(c_int) -> *const c_char = "mpv_error_string",
}

pub fn load() -> Result<Option<&'static Api>> {
    use std::os::windows::ffi::OsStrExt;
    static API: OnceLock<Api> = OnceLock::new();
    if let Some(api) = API.get() {
        return Ok(Some(api));
    }
    let path = std::env::current_exe()?
        .with_file_name("bin")
        .join("libmpv-2.dll");
    if !path.try_exists()? {
        return Ok(None);
    }
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // Only the app's bin directory and System32 may provide dependencies.
    unsafe {
        let module = LoadLibraryExW(
            wide.as_ptr(),
            ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if module.is_null() {
            return Err(std::io::Error::last_os_error()).context("Loading libmpv-2.dll");
        }
        // Signatures and repr(C) layouts match mpv/client.h, API major 2.
        let api = Api::resolve(module)?;
        ensure!((api.version)() >> 16 == 2, "Unsupported libmpv ABI");
        Ok(Some(API.get_or_init(|| api)))
    }
}

// Drop after both decoders, including error paths where Lua shutdown can race a frame write.
struct PreviewFiles;
impl Drop for PreviewFiles {
    fn drop(&mut self) {
        if let Some(dir) = std::env::var_os("TEMP") {
            for slot in 0..=1 {
                let name = format!("cinema-{}-{slot}.bgra", std::process::id());
                let _ = std::fs::remove_file(Path::new(&dir).join(name));
            }
        }
    }
}

struct Player<'a> {
    api: &'a Api,
    handle: Handle,
}
impl Drop for Player<'_> {
    fn drop(&mut self) {
        unsafe { (self.api.destroy)(self.handle) }
    }
}

enum Update {
    Idle,
    Other,
    Closed,
    Message(String),
    Position(f64),
    End(c_int),
}

impl Player<'_> {
    fn check(&self, code: c_int) -> Result<()> {
        if code < 0 {
            let error = unsafe { CStr::from_ptr((self.api.error)(code)) };
            bail!("libmpv: {}", error.to_string_lossy());
        }
        Ok(())
    }

    fn option(&self, key: &str, value: &str) -> Result<()> {
        let name = CString::new(key)?;
        let value = CString::new(value)?;
        self.check(unsafe { (self.api.option)(self.handle, name.as_ptr(), value.as_ptr()) })
            .with_context(|| format!("Setting mpv option {key}"))
    }

    fn command(&self, args: &[&str]) -> Result<()> {
        let args = args
            .iter()
            .map(|s| CString::new(*s))
            .collect::<Result<Vec<_>, _>>()?;
        let mut argv: Vec<_> = args.iter().map(|s| s.as_ptr()).collect();
        argv.push(ptr::null());
        self.check(unsafe { (self.api.command)(self.handle, argv.as_ptr()) })
    }

    fn scripts(&self, paths: &[&str]) -> Result<()> {
        // Windows file lists use semicolons. Do not interpret a directory
        // containing this separator as additional scripts.
        ensure!(
            paths.iter().all(|p| !p.contains(';')),
            "Unsupported semicolon in script directory"
        );
        self.option("scripts", &paths.join(";"))
    }

    fn start(&self, path: &str) -> Result<()> {
        self.option("idle", "once")?;
        self.check(unsafe { (self.api.init)(self.handle) })?;
        self.command(&["loadfile", path])
    }

    fn next(&mut self, timeout: f64) -> Result<Update> {
        // mpv owns the event and its strings until the next wait on this handle.
        unsafe {
            let e = &*(self.api.wait)(self.handle, timeout);
            match e.id {
                0 => return Ok(Update::Idle),
                1 => return Ok(Update::Closed), // MPV_EVENT_SHUTDOWN
                // mpv_event_end_file starts with mpv_end_file_reason.
                7 => return Ok(Update::End(*e.data.cast::<c_int>())),
                22 => {
                    let prop = &*e.data.cast::<Property>();
                    if e.userdata == 1 && prop.format == MPV_FORMAT_DOUBLE && !prop.data.is_null() {
                        return Ok(Update::Position(*prop.data.cast::<f64>()));
                    }
                }
                16 => {
                    let msg = &*e.data.cast::<Message>();
                    if msg.count == 2 && CStr::from_ptr(*msg.args) == c"moonlit-event" {
                        return Ok(Update::Message(
                            CStr::from_ptr(*msg.args.add(1))
                                .to_string_lossy()
                                .into_owned(),
                        ));
                    }
                }
                24 => bail!("libmpv event queue overflow"),
                _ => {}
            }
        }
        Ok(Update::Other)
    }
}

impl Api {
    fn player(&self) -> Result<Player<'_>> {
        let handle = unsafe { (self.create)() };
        ensure!(!handle.is_null(), "mpv_create failed");
        Ok(Player { api: self, handle })
    }

    fn preview(&self, path: &str, script: &Path, width: u32, idle: u8) -> Result<Player<'_>> {
        ensure!(
            (128..=480).contains(&width) && width.is_multiple_of(16),
            "Invalid preview size"
        );
        let size = format!("{width}:{}", width * 9 / 16);
        let player = self.player()?;
        for (key, value) in [
            ("ytdl", "no"),
            ("pause", "yes"),
            ("audio", "no"),
            ("sub", "no"),
            ("sub-auto", "no"),
            ("vo", "null"),
            ("vd-lavc-threads", "2"),
            ("demuxer-max-bytes", "8MiB"),
        ] {
            player.option(key, value)?;
        }
        player.option("vf",&format!("lavfi=[scale={size}:force_original_aspect_ratio=decrease,pad={size}:(ow-iw)/2:(oh-ih)/2,format=bgra]"))?;
        player.scripts(&[&script.to_string_lossy()])?;
        player.option(
            "script-opts",
            &format!(
                "preview-embedded=1,preview-parent={},preview-idle={idle}",
                std::process::id()
            ),
        )?;
        player.start(path)?;
        Ok(player)
    }

    pub fn play(
        &self,
        options: &Command,
        path: &str,
        script: &Path,
        receive: &mut dyn FnMut(&str) -> Result<()>,
    ) -> Result<()> {
        let _files = PreviewFiles;
        let mut main = self.player()?;
        main.option("input-default-bindings", "yes")?;
        main.option("input-vo-keyboard", "yes")?;
        let mut idle = 8;
        let mut scripts = Vec::new();
        for arg in options.get_args() {
            let arg = arg
                .to_str()
                .context("Non-UTF8 mpv argument")?
                .trim_start_matches("--");
            let (key, value) = if let Some(pair) = arg.split_once('=') {
                pair
            } else if let Some(key) = arg.strip_prefix("no-") {
                (key, "no")
            } else {
                (arg, "yes")
            };
            match key {
                "script" => scripts.push(value),
                "script-opts" => {
                    if value.split(',').any(|v| v == "cinema-mode=efficiency") {
                        idle = 2;
                    }
                    main.option(key, &format!("{value},cinema-embedded=1"))?;
                }
                _ => main.option(key, value)?,
            }
        }
        main.scripts(&scripts)?;
        main.start(path)?;
        main.check(unsafe {
            (self.observe)(main.handle, 1, c"time-pos".as_ptr(), MPV_FORMAT_DOUBLE)
        })?;
        let mut last: Option<f64> = None;
        let mut saved_at: Option<std::time::Instant> = None;
        let mut wanted = String::new();
        let mut listening = false;
        let mut awaiting_frame = false;
        let mut preview: Option<Player<'_>> = None;
        loop {
            let mut closed = false;
            let timeout = if preview.is_none() {
                -1.0
            } else if awaiting_frame {
                0.016
            } else {
                0.5
            };
            match main.next(timeout)? {
                Update::Closed => break,
                Update::Idle | Update::Other => {}
                Update::Position(pos) => {
                    if saved_at.is_none_or(|t| t.elapsed().as_secs() >= 5) {
                        saved_at = Some(std::time::Instant::now());
                        receive(&format!("PC:pos:{pos}"))?;
                    }
                    last = Some(pos);
                }
                Update::End(0) => {
                    last = None;
                    receive("PC:done:1")?;
                }
                Update::End(4) => bail!("libmpv could not decode the file"),
                Update::End(_) => {}
                Update::Message(line) => {
                    if let Some(width) = line.strip_prefix("PC:preview:") {
                        listening = false;
                        wanted.clear();
                        awaiting_frame = true;
                        preview = self.preview(path, script, width.parse()?, idle).ok();
                        closed = preview.is_none();
                    } else if let Some(key) = line.strip_prefix("PC:seek-preview:") {
                        wanted = key.to_owned();
                        awaiting_frame = key != "-";
                        if listening && let Some(p) = &preview {
                            closed = p.command(&["script-message", "moonlit-seek", key]).is_err();
                        }
                    } else if line.starts_with("PC:preview-stop:") {
                        closed = true;
                    } else {
                        receive(&line)?;
                    }
                }
            }
            if let Some(p) = &mut preview {
                loop {
                    match p.next(0.) {
                        Ok(Update::Message(line)) if line == "ready" => {
                            listening = true;
                            closed |= p
                                .command(&["script-message", "moonlit-seek", &wanted])
                                .is_err();
                        }
                        Ok(Update::Message(line)) if line.split(':').next() == Some(&wanted) => {
                            awaiting_frame = !line.ends_with(":1");
                            main.command(&["script-message", "moonlit-frame", &line])?;
                        }
                        Ok(Update::Closed | Update::End(_)) | Err(_) => {
                            closed = true;
                            break;
                        }
                        Ok(Update::Idle) => break,
                        _ => {}
                    }
                }
            }
            if closed {
                let status = if preview.is_some() {
                    "closed"
                } else {
                    "failed"
                };
                preview = None;
                main.command(&["script-message", "moonlit-preview-closed", status])?;
            }
        }
        if let Some(pos) = last {
            receive(&format!("PC:pos:{pos}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires libmpv and CINEMA_TEST_CLIP lasting at least two seconds"]
    fn preview_refines_latest_request() -> Result<()> {
        let api = load()?.context("missing libmpv")?;
        let mut options = Command::new("mpv");
        options.args([
            "--pause",
            "--vo=null",
            "--ao=null",
            "--script=tests/preview.lua",
        ]);
        let mut exact = false;
        api.play(
            &options,
            &std::env::var("CINEMA_TEST_CLIP")?,
            Path::new("src/preview.lua"),
            &mut |line| {
                exact |= line == "PC:exact:1";
                Ok(())
            },
        )?;
        assert!(exact);
        Ok(())
    }
}
