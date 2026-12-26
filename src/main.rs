#![windows_subsystem = "windows"]

#[cfg(windows)]
mod libmpv;
mod library;
mod name;
mod player;
#[cfg(windows)]
mod shadow;
mod tracks;
#[cfg(windows)]
mod tray;

use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{path::Path, sync::mpsc, thread};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
#[cfg(windows)]
use tao::{
    dpi::{PhysicalPosition, PhysicalSize},
    platform::windows::{
        EventLoopBuilderExtWindows, IconExtWindows, WindowBuilderExtWindows, WindowExtWindows,
    },
    window::{Fullscreen, Icon, ResizeDirection, Window},
};
#[cfg(windows)]
use windows_sys::{
    Win32::UI::{
        Input::KeyboardAndMouse::{
            EnableWindow, GetActiveWindow, SetFocus, VK_DOWN, VK_LEFT, VK_RIGHT, VK_SPACE, VK_UP,
        },
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{
            FindWindowExW, GA_ROOT, GetAncestor, MSG, PostMessageW, WM_ACTIVATE, WM_APP, WM_CLOSE,
            WM_KEYDOWN, WM_KEYUP,
        },
    },
    core::w,
};
use wry::{WebContext, WebViewBuilder};

#[cfg(windows)]
#[derive(Default)]
struct PlayerWindow {
    suppress_shadow: bool,
    library_bounds: Option<(PhysicalPosition<i32>, PhysicalSize<u32>, bool)>,
    size: Option<PhysicalSize<u32>>,
}

#[cfg(windows)]
impl PlayerWindow {
    const DEFAULT: PhysicalSize<u32> = PhysicalSize::new(1344, 756);

    fn load(db: &rusqlite::Connection) -> Self {
        let size = db
            .query_row(
                "SELECT value FROM settings WHERE key='player_size'",
                [],
                |row| row.get::<_, String>(0),
            )
            .ok()
            .and_then(|v| serde_json::from_str::<[u32; 2]>(&v).ok())
            .filter(|[w, h]| *w >= 780 && *h >= 440)
            .map(|[w, h]| PhysicalSize::new(w, h));
        Self {
            size,
            ..Self::default()
        }
    }

    fn save(&self, db: &rusqlite::Connection) -> rusqlite::Result<usize> {
        let size = self.size.unwrap_or(Self::DEFAULT);
        db.execute(
            "INSERT OR REPLACE INTO settings VALUES('player_size',?)",
            [json!([size.width, size.height]).to_string()],
        )
    }

    fn begin(&mut self, window: &Window) {
        let monitor = window.current_monitor();
        let maximized = window.is_maximized();
        if maximized {
            window.set_maximized(false);
        }
        self.library_bounds = Some((
            window.outer_position().unwrap_or_default(),
            window.inner_size(),
            maximized,
        ));
        window.set_min_inner_size(Some(PhysicalSize::new(780, 440)));
        window.set_fullscreen(Some(Fullscreen::Borderless(monitor)));
    }

    fn remember(&mut self, window: &Window) {
        if window.fullscreen().is_none() && !window.is_maximized() && !window.is_minimized() {
            let size = window.inner_size();
            if size.width >= 780 && size.height >= 440 {
                self.size = Some(size);
            }
        }
    }

    fn finish(&mut self, window: &Window) {
        self.remember(window);
        window.set_fullscreen(None);
        if window.is_maximized() {
            window.set_maximized(false);
        }
        if let Some((pos, size, maximized)) = self.library_bounds.take() {
            window.set_outer_position(pos);
            window.set_min_inner_size(Some(LogicalSize::new(780, 600)));
            window.set_inner_size(size);
            if maximized {
                window.set_maximized(true);
            }
        }
    }

    fn set_fullscreen(&mut self, window: &Window, enter: bool) {
        let monitor = window.current_monitor();
        if enter {
            self.remember(window);
            // Tao clips maximized frameless windows to rcWork, even in fullscreen.
            if window.is_maximized() {
                window.set_maximized(false);
            }
            window.set_fullscreen(Some(Fullscreen::Borderless(monitor)));
        } else {
            window.set_fullscreen(None);
            if window.is_maximized() {
                window.set_maximized(false);
            }
            let mut size = self.size.unwrap_or(Self::DEFAULT);
            if let Some(screen) = monitor {
                let area = screen.size();
                let origin = screen.position();
                if size.width >= area.width {
                    size.width = area.width * 95 / 100;
                }
                if size.height >= area.height {
                    size.height = area.height * 95 / 100;
                }
                window.set_outer_position(PhysicalPosition::new(
                    origin.x + ((area.width - size.width) / 2) as i32,
                    origin.y + ((area.height - size.height) / 2) as i32,
                ));
            }
            window.set_inner_size(size);
        }
    }

    fn command(&mut self, window: &Window, command: &str) {
        use ResizeDirection::*;
        match command {
            "pin" => {
                let pinned = !window.is_always_on_top();
                window.set_always_on_top(pinned);
                shadow::set(window, pinned && !self.suppress_shadow);
            }
            "reset-size" if self.library_bounds.is_some() => {
                self.size = Some(Self::DEFAULT);
                self.set_fullscreen(window, false);
            }
            "minimize" => window.set_minimized(true),
            "close" => unsafe {
                PostMessageW(window.hwnd() as _, WM_CLOSE, 0, 0);
            },
            "maximize" if window.fullscreen().is_some() => self.set_fullscreen(window, false),
            "maximize" => {
                if self.library_bounds.is_some() {
                    self.remember(window);
                }
                window.set_maximized(!window.is_maximized());
            }
            _ if window.fullscreen().is_some() => (),
            "move" => {
                let _ = window.drag_window();
            }
            _ if window.is_maximized() => (),
            edge => {
                let direction = match edge {
                    "n" => North,
                    "s" => South,
                    "w" => West,
                    "e" => East,
                    "nw" => NorthWest,
                    "ne" => NorthEast,
                    "sw" => SouthWest,
                    "se" => SouthEast,
                    _ => return,
                };
                let _ = window.drag_resize_window(direction);
            }
        }
    }
}

#[cfg(windows)]
fn video_child(parent: isize) -> windows_sys::Win32::Foundation::HWND {
    unsafe {
        FindWindowExW(
            parent as _,
            std::ptr::null_mut(),
            w!("mpv"),
            std::ptr::null(),
        )
    }
}

// WM_ACTIVATE also fires when Windows restores focus to a WebView child.
// Defer until the host has finished its own focus restoration.
#[cfg(windows)]
unsafe extern "system" fn restore_video_focus(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    _id: usize,
    _data: usize,
) -> isize {
    const RESTORE: u32 = WM_APP + 0x421;
    unsafe {
        if msg == RESTORE {
            if GetActiveWindow() == hwnd {
                video_window(hwnd as isize, false);
            }
            return 0;
        }
        if msg == WM_ACTIVATE && wp as u16 != 0 {
            PostMessageW(hwnd, RESTORE, 0, 0);
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

// Keys can arrive before the deferred focus change.
#[cfg(windows)]
fn forward_video_key(msg: &MSG) -> bool {
    if msg.hwnd.is_null()
        || !matches!(msg.message, WM_KEYDOWN | WM_KEYUP)
        || !matches!(
            msg.wParam as u16,
            VK_SPACE | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN
        )
    {
        return false;
    }
    let root = unsafe { GetAncestor(msg.hwnd, GA_ROOT) };
    if root.is_null() {
        return false;
    }
    let child = video_child(root as isize);
    !child.is_null()
        && child != msg.hwnd
        && unsafe { PostMessageW(child, msg.message, msg.wParam, msg.lParam) != 0 }
}

#[cfg(windows)]
fn video_window(parent: isize, close: bool) {
    // mpv disables input on an embedded child by default. Give the child focus
    // only after file-loaded, and never retain its handle between sessions.
    unsafe {
        let child = video_child(parent);
        if !child.is_null() {
            if close {
                PostMessageW(child, WM_CLOSE, 0, 0);
            } else {
                EnableWindow(child, 1);
                if GetActiveWindow() == parent as _ {
                    SetFocus(child);
                }
            }
        }
    }
}

fn main() {
    if let Err(e) = run() {
        rfd::MessageDialog::new()
            .set_title("Moonlit")
            .set_description(format!("{e:#}"))
            .show();
    }
}

fn library_view(
    window: &tao::window::Window,
    tx: mpsc::Sender<Value>,
    controls: tao::event_loop::EventLoopProxy<Value>,
    restore: Value,
) -> Result<(wry::WebView, WebContext)> {
    let mut context = WebContext::new(Some(library::home().join("WebView")));
    let builder = WebViewBuilder::new_with_web_context(&mut context);
    #[cfg(windows)]
    let builder = builder.with_background_color((12, 15, 22, 255));
    #[cfg(not(windows))]
    let builder = builder.with_initialization_script("window.nativeFrame=true");
    let builder = builder.with_initialization_script(format!("window.libraryReturn={restore};"));
    let (images, requests) = mpsc::channel::<(i64, wry::RequestAsyncResponder)>();
    let reader = rusqlite::Connection::open_with_flags(
        library::home().join("cinema.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    thread::spawn(move || {
        for (id, respond) in requests {
            let jpeg = library::image(&reader, id).ok();
            respond.respond(
                wry::http::Response::builder()
                    .status(if jpeg.is_some() { 200 } else { 404 })
                    .header("Content-Type", "image/jpeg")
                    .header("Cache-Control", "no-store")
                    .body(jpeg.unwrap_or_default())
                    .unwrap(),
            );
        }
    });
    let builder = builder
        .with_asynchronous_custom_protocol("moonlit".into(), move |_, req, respond| {
            let id = req
                .uri()
                .path()
                .strip_prefix('/')
                .and_then(|v| v.parse().ok())
                .unwrap_or_default();
            let _ = images.send((id, respond));
        })
        .with_html(include_str!("index.html").replace(
            "__APP_ICON__",
            &STANDARD.encode(include_bytes!("../assets/icon.ico")),
        ))
        .with_ipc_handler(move |req| {
            if let Ok(v) = serde_json::from_str::<Value>(req.body()) {
                if let Some(command) = v["chrome"].as_str() {
                    let _ = controls.send_event(json!({"chrome":command}));
                } else {
                    let _ = tx.send(v);
                }
            }
        })
        .with_navigation_handler(|url| {
            url.starts_with("about:blank") || url.starts_with("data:text/html")
        });
    #[cfg(target_os = "linux")]
    let view = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().expect("GTK window container"))?
    };
    #[cfg(not(target_os = "linux"))]
    let view = builder.build(window)?;
    Ok((view, context))
}

fn run() -> Result<()> {
    let db = library::db()?;
    for path in std::env::args().skip(1).filter(|s| Path::new(s).is_dir()) {
        db.execute("INSERT OR IGNORE INTO folders VALUES(?)", [path])?;
    }
    #[cfg(not(windows))]
    let events = EventLoopBuilder::<Value>::with_user_event().build();
    #[cfg(windows)]
    let events = EventLoopBuilder::<Value>::with_user_event()
        .with_msg_hook(|msg| forward_video_key(unsafe { &*msg.cast::<MSG>() }))
        .build();
    let builder = WindowBuilder::new()
        .with_title("Moonlit  ·  Promotion Software")
        .with_inner_size(LogicalSize::new(1220, 820))
        .with_min_inner_size(LogicalSize::new(780, 600));
    #[cfg(windows)]
    let builder = builder
        .with_background_color((12, 15, 22, 255))
        // WebView2 and mpv draw into child windows. The host needs no backing bitmap.
        .with_no_redirection_bitmap(true)
        .with_decorations(false)
        .with_window_icon(Some(Icon::from_resource(1, None)?));
    let window = builder.build(&events)?;
    let proxy = events.create_proxy();
    let controls = proxy.clone();
    #[cfg(windows)]
    let tray = tray::create(proxy.clone(), library::russian(&db)?)?;
    #[cfg(windows)]
    let hwnd = window.hwnd();
    #[cfg(not(windows))]
    let hwnd = 0;
    let (tx, rx) = mpsc::channel::<Value>();
    thread::spawn(move || {
        let emit = |v: Value| {
            let _ = proxy.send_event(v);
        };
        let mut paths = Vec::<String>::new();
        let mut playback_error = None;
        for req in rx {
            let mut unloaded = false;
            let result = (|| -> Result<()> {
                let ru = library::russian(&db)?;
                let profile = player::profile(&db)?;
                emit(json!({"ru":ru,"profile":profile}));
                let path = req["path"].as_str().unwrap_or_default();
                match req["action"].as_str() {
                    Some("profile") => {
                        player::save_option(&db, "mode", path)?;
                        emit(json!({"profile":player::profile(&db)?}));
                        return Ok(());
                    }
                    Some("restore") => {
                        emit(json!({"roots":library::folders(&db)?}));
                        let mut cached = db.prepare("SELECT data FROM media WHERE path=?")?;
                        for path in &paths {
                            let data: String = cached.query_row([path], |row| row.get(0))?;
                            emit(library::item_event(&db, &serde_json::from_str(&data)?)?);
                        }
                        if let Some(error) = playback_error.take() {
                            emit(json!({"error":error}));
                        }
                        return Ok(());
                    }
                    Some("language") => {
                        db.execute(
                            "INSERT OR REPLACE INTO settings VALUES('language',?)",
                            [if ru { "en" } else { "ru" }],
                        )?;
                        emit(json!({"ru":!ru}));
                        return Ok(());
                    }
                    Some("add") => {
                        if let Some(dir) = rfd::FileDialog::new()
                            .set_title(if ru {
                                "Добавить в медиатеку"
                            } else {
                                "Add to library"
                            })
                            .pick_folder()
                        {
                            db.execute(
                                "INSERT OR IGNORE INTO folders VALUES(?)",
                                [dir.display().to_string()],
                            )?;
                        }
                    }
                    Some("remove") => {
                        db.execute("DELETE FROM folders WHERE path=?", [path])?;
                    }
                    Some("choose" | "play") => {
                        let file = Path::new(path);
                        ensure!(
                            library::folders(&db)?.iter().any(|r| file.starts_with(r))
                                && db.query_row(
                                    "SELECT EXISTS(SELECT 1 FROM media WHERE path=?)",
                                    [path],
                                    |r| r.get::<_, bool>(0)
                                )?,
                            "File outside the library"
                        );
                        let media = library::load(&db, file)?;
                        if req["action"] == "choose" {
                            player::choose(
                                &db,
                                &media,
                                req["kind"].as_str().unwrap_or_default(),
                                req["index"].as_i64().unwrap_or(-2),
                            )?;
                        } else {
                            unloaded = cfg!(windows) && profile == "efficiency";
                            emit(json!({"playing":true, "unload":unloaded}));
                            let result =
                                player::play(&db, &media, req["restart"] == true, hwnd, |action| {
                                    emit(json!({"video":action}))
                                });
                            emit(json!({"playing":false, "restore":req["state"]}));
                            result?;
                            // Restore the library before FFmpeg decodes the resume frame.
                            library::capture_resume(&db, &media)?;
                            if unloaded {
                                return Ok(());
                            }
                        }
                        emit(library::item_event(&db, &media)?);
                        let mut rows=db.prepare("SELECT data FROM media WHERE json_extract(data,'$.scope')=? AND path<>?")?;
                        let prefs = library::pref(&db, &media.scope)?;
                        for row in
                            rows.query_map([&media.scope, &media.path], |r| r.get::<_, String>(0))?
                        {
                            if let Ok(item) = serde_json::from_str::<library::Media>(&row?) {
                                emit(
                                    json!({"chosen":player::selection(&db,&item)?,"path":item.path,"prefs":prefs}),
                                );
                            }
                        }
                        return Ok(());
                    }
                    Some("scan") => {}
                    _ => return Ok(()),
                }
                paths.clear();
                library::scan(&db, |event| {
                    if let Some(path) = event["media"]["path"].as_str() {
                        paths.push(path.to_owned());
                    }
                    emit(event);
                })
            })();
            // The new page will request its snapshot once its IPC handler is ready.
            if unloaded {
                playback_error = result.err().map(|e| format!("{e:#}"));
                continue;
            }
            if let Err(e) = result {
                emit(json!({"error":format!("{e:#}")}));
            }
            emit(json!({"finished":true}));
        }
    });
    let create_view = move |window: &tao::window::Window, restore: Value| {
        library_view(window, tx.clone(), controls.clone(), restore)
    };
    #[cfg(windows)]
    let mut view = Some(create_view(&window, Value::Null)?);
    #[cfg(not(windows))]
    let view = Some(create_view(&window, Value::Null)?);
    #[cfg(windows)]
    ensure!(
        unsafe { SetWindowSubclass(hwnd as _, Some(restore_video_focus), 1, 0) } != 0,
        "Could not register player focus handler"
    );
    let mut playing = false;
    let mut closing = false;
    #[cfg(windows)]
    let mut maximized = false;
    #[cfg(windows)]
    let settings = library::db()?;
    #[cfg(windows)]
    let mut player_window = PlayerWindow::load(&settings);
    events.run(move |event, _, flow| {
        #[cfg(windows)]
        let _keep_alive = &tray;
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(data) => {
                #[cfg(windows)]
                {
                    if let Some(command) = data["chrome"]
                        .as_str()
                        .or_else(|| data["video"].as_str()?.strip_prefix("chrome-"))
                    {
                        player_window.command(&window, command);
                        return;
                    }
                    if data["tray"] == "open" {
                        window.set_visible(true);
                        window.set_minimized(false);
                        window.set_focus();
                        if playing {
                            video_window(hwnd, false);
                        }
                        return;
                    }
                    if data["tray"] == "exit" {
                        if playing {
                            closing = true;
                            video_window(hwnd, true)
                        } else {
                            *flow = ControlFlow::Exit;
                        }
                        return;
                    }
                    if let Some(action) = data["video"].as_str() {
                        if action == "toggle" || action == "window" {
                            let enter = action == "toggle" && window.fullscreen().is_none();
                            player_window.set_fullscreen(&window, enter);
                        }
                        video_window(hwnd, closing);
                        return;
                    }
                }
                if let Some(state) = data["playing"].as_bool() {
                    playing = state;
                    #[cfg(windows)]
                    if playing {
                        if let Some((page, _)) = &view {
                            let _ = page.focus_parent();
                            let _ = page.set_visible(false);
                        }
                        if data["unload"] == true {
                            view.take();
                            player_window.suppress_shadow = true;
                            shadow::set(&window, false);
                        }
                        player_window.begin(&window);
                    } else if !closing {
                        player_window.finish(&window);
                        if player_window.suppress_shadow {
                            player_window.suppress_shadow = false;
                            shadow::set(&window, window.is_always_on_top());
                        }
                        let _ = player_window.save(&settings);
                        if view.is_none() {
                            match create_view(
                                &window,
                                json!({"state":data["restore"], "maximized":window.is_maximized()}),
                            ) {
                                Ok(new_view) => view = Some(new_view),
                                Err(err) => {
                                    rfd::MessageDialog::new()
                                        .set_title("Moonlit")
                                        .set_description(err.to_string())
                                        .show();
                                    *flow = ControlFlow::Exit;
                                    return;
                                }
                            }
                        }
                        if let Some((page, _)) = &view {
                            let _ = page.set_visible(true);
                            let _ = page.focus();
                        }
                    }
                    if closing && !playing {
                        *flow = ControlFlow::Exit;
                    }
                    return;
                }
                if let Some((page, _)) = &view {
                    let _ = page.evaluate_script(&format!("receive({data})"));
                }
            }
            #[cfg(windows)]
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } if maximized != window.is_maximized() => {
                maximized = window.is_maximized();
                if let Some((page, _)) = &view {
                    let _ = page.evaluate_script(&format!("window.setMaximized?.({maximized})"));
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if playing {
                    closing = true;
                    #[cfg(windows)]
                    video_window(hwnd, true);
                } else {
                    *flow = ControlFlow::Exit
                }
            }
            _ => {}
        }
    })
}

#[cfg(windows)]
#[test]
#[ignore = "activates two native windows and requires mpv"]
fn video_recovers_keyboard_focus() {
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{GetFocus, SetActiveWindow},
        WindowsAndMessaging::{DispatchMessageW, PM_REMOVE, PeekMessageW},
    };
    fn pump(ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
    let events = EventLoopBuilder::<()>::new().with_any_thread(true).build();
    let make_window = || {
        WindowBuilder::new()
            .with_inner_size(LogicalSize::new(220, 120))
            .with_title("Cinema focus test")
            .build(&events)
            .unwrap()
    };
    let host = make_window();
    let other = make_window();
    let hwnd = host.hwnd();
    unsafe {
        assert_ne!(
            SetWindowSubclass(hwnd as _, Some(restore_video_focus), 1, 0),
            0
        );
    }
    let mut mpv = library::tool("mpv.exe")
        .args([
            "--no-config",
            "--force-window=immediate",
            "--idle=yes",
            "--no-terminal",
            &format!("--wid={hwnd}"),
        ])
        .spawn()
        .unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pump(900);
        let video = video_child(hwnd);
        assert!(!video.is_null());
        for _ in 0..3 {
            unsafe {
                SetActiveWindow(other.hwnd() as _);
            }
            pump(120);
            assert_ne!(unsafe { GetFocus() }, video);
            unsafe {
                SetActiveWindow(hwnd as _);
            }
            pump(150);
            assert_eq!(unsafe { GetActiveWindow() }, hwnd as _);
            assert_eq!(unsafe { GetFocus() }, video);
        }
    }));
    let _ = mpv.kill();
    let _ = mpv.wait();
    if let Err(e) = result {
        std::panic::resume_unwind(e)
    }
}

#[cfg(windows)]
#[test]
fn pin_toggles_native_topmost_and_shadow() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GW_HWNDPREV, GWL_EXSTYLE, GetWindow, GetWindowLongPtrW, WS_EX_TOPMOST,
    };
    let events = EventLoopBuilder::new().with_any_thread(true).build();
    let window = WindowBuilder::new()
        .with_position(PhysicalPosition::new(-20000, -20000))
        .with_focused(false)
        .with_decorations(false)
        .build(&events)
        .unwrap();
    let mut player = PlayerWindow::default();
    for pinned in [true, false] {
        player.command(&window, "pin");
        window.set_outer_position(PhysicalPosition::new(-19000, -19000));
        window.set_inner_size(PhysicalSize::new(860, 510));
        if pinned {
            let other = WindowBuilder::new()
                .with_position(PhysicalPosition::new(-19000, -19000))
                .with_focused(false)
                .build(&events)
                .unwrap();
            let mut above = other.hwnd() as windows_sys::Win32::Foundation::HWND;
            while !above.is_null() && above != window.hwnd() as _ {
                above = unsafe { GetWindow(above, GW_HWNDPREV) };
            }
            assert!(
                !above.is_null(),
                "pinned window must be above the newer window"
            );
        }
        let style = unsafe { GetWindowLongPtrW(window.hwnd() as _, GWL_EXSTYLE) };
        assert_eq!(style as u32 & WS_EX_TOPMOST != 0, pinned);
        assert_eq!(shadow::attached(&window), pinned);
    }
    player.suppress_shadow = true;
    player.command(&window, "pin");
    assert!(window.is_always_on_top());
    assert!(!shadow::attached(&window));
}

#[cfg(windows)]
#[test]
#[ignore = "opens a native window on each connected monitor"]
fn fullscreen_covers_monitor_and_restores_window() {
    use tao::{dpi::PhysicalPosition, platform::windows::EventLoopBuilderExtWindows};
    let events = EventLoopBuilder::<()>::new().with_any_thread(true).build();
    let mut player = PlayerWindow::default();
    for monitor in events.available_monitors() {
        let origin = monitor.position();
        let window = WindowBuilder::new()
            .with_decorations(false)
            .with_position(PhysicalPosition::new(origin.x + 30, origin.y + 30))
            .with_inner_size(LogicalSize::new(920, 660))
            .build(&events)
            .unwrap();
        for maximized in [false, true, false] {
            window.set_maximized(maximized);
            let before = (window.inner_position().unwrap(), window.inner_size());
            eprintln!("{origin:?} {:?} maximized={maximized}", monitor.size());
            player.begin(&window);
            assert_eq!(window.inner_position().unwrap(), origin);
            assert_eq!(window.inner_size(), monitor.size());
            player.command(&window, "maximize");
            assert!(!window.is_maximized());
            if monitor.size().width >= 1415 && monitor.size().height >= 796 {
                assert_eq!(window.inner_size(), PlayerWindow::DEFAULT);
                let custom = PhysicalSize::new(960, 540);
                window.set_inner_size(custom);
                player.set_fullscreen(&window, true);
                player.set_fullscreen(&window, false);
                assert_eq!(window.inner_size(), custom);
                let db = library::init(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
                player.save(&db).unwrap();
                assert_eq!(PlayerWindow::load(&db).size, Some(custom));
                player.command(&window, "reset-size");
                assert_eq!(window.inner_size(), PlayerWindow::DEFAULT);
            }
            player.finish(&window);
            assert_eq!(window.is_maximized(), maximized);
            assert_eq!(
                (window.inner_position().unwrap(), window.inner_size()),
                before
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn embedded_window_and_tray_icons_load() {
    Icon::from_resource(1, None).unwrap();
    tray_icon::Icon::from_resource(1, Some((32, 32))).unwrap();
}

#[cfg(windows)]
#[test]
#[ignore = "requires an isolated LOCALAPPDATA under target and CINEMA_TEST_CLIP"]
fn library_image_and_browser_release() -> Result<()> {
    use std::time::{Duration, Instant};
    use tao::platform::run_return::EventLoopExtRunReturn;
    use wry::WebViewExtWindows;
    let root = std::env::current_dir()?.join("target").canonicalize()?;
    ensure!(
        std::env::var("LOCALAPPDATA")
            .map(std::path::PathBuf::from)?
            .canonicalize()?
            .starts_with(root),
        "Use an isolated test directory"
    );
    let db = library::db()?;
    let media = library::load(&db, Path::new(&std::env::var("CINEMA_TEST_CLIP")?))?;
    let item = library::item_event(&db, &media)?;
    let mut events = EventLoopBuilder::<Value>::with_user_event()
        .with_any_thread(true)
        .build();
    let window = WindowBuilder::new().with_visible(false).build(&events)?;
    let (tx, rx) = mpsc::channel();
    let view = library_view(&window, tx, events.create_proxy(), Value::Null)?;
    let mut pid = 0;
    unsafe {
        view.0.webview().BrowserProcessId(&mut pid)?;
    }
    let alive = || -> Result<bool> {
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output()?;
        ensure!(out.status.success(), "tasklist failed");
        Ok(String::from_utf8_lossy(&out.stdout).contains("msedgewebview2.exe"))
    };
    assert!(alive()?, "WebView2 browser PID missing");
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut loaded = false;
    events.run_return(|_, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(25));
        if let Ok(msg) = rx.try_recv() {
            if msg["action"] == "scan" {
                view.0.evaluate_script(&format!(r#"
                    receive({item}); receive({{finished:true}});
                    const cover=document.querySelector('.hero img');
                    const card=document.querySelector('.shelf button');
                    draw();
                    cover.decode().then(()=>window.ipc.postMessage(JSON.stringify({{loaded:cover.naturalWidth>0 && card===document.querySelector('.shelf button')}})));
                "#)).unwrap();
            } else if let Some(ok) = msg["loaded"].as_bool() {
                loaded = ok;
                *flow = ControlFlow::Exit;
            }
        }
        if Instant::now() > deadline {
            *flow = ControlFlow::Exit;
        }
    });
    drop(view);
    assert!(
        loaded,
        "WebView did not decode the cover or reused card was lost"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while alive()? {
        ensure!(Instant::now() < deadline, "WebView2 browser still running");
        thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}
