#![windows_subsystem = "windows"]

mod icon;
mod library;
mod name;
mod player;
mod tracks;
mod tray;

use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{path::Path, sync::mpsc, thread};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::windows::WindowExtWindows,
    window::{Fullscreen, WindowBuilder},
};
use windows_sys::{
    Win32::UI::{
        Input::KeyboardAndMouse::{EnableWindow, SetFocus},
        WindowsAndMessaging::{FindWindowExW, PostMessageW, WM_CLOSE},
    },
    core::w,
};
use wry::{WebContext, WebViewBuilder};

fn video_window(parent: isize, close: bool) {
    // mpv disables input on an embedded child by default. Give the child focus
    // only after file-loaded, and never retain its handle between sessions.
    unsafe {
        let child = FindWindowExW(
            parent as _,
            std::ptr::null_mut(),
            w!("mpv"),
            std::ptr::null(),
        );
        if !child.is_null() {
            if close {
                PostMessageW(child, WM_CLOSE, 0, 0);
            } else {
                EnableWindow(child, 1);
                SetFocus(child);
            }
        }
    }
}

fn main() {
    if let Err(e) = run() {
        rfd::MessageDialog::new()
            .set_title("Promotion Cinema")
            .set_description(format!("{e:#}"))
            .show();
    }
}
fn run() -> Result<()> {
    let db = library::db()?;
    for path in std::env::args().skip(1).filter(|s| Path::new(s).is_dir()) {
        db.execute("INSERT OR IGNORE INTO folders VALUES(?)", [path])?;
    }
    let events = EventLoopBuilder::<Value>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Promotion Cinema  ·  Promotion Software")
        .with_inner_size(LogicalSize::new(1220, 820))
        .with_min_inner_size(LogicalSize::new(780, 600))
        .with_window_icon(icon::window_icon())
        .build(&events)?;
    let proxy = events.create_proxy();
    let tray = tray::create(proxy.clone(), library::russian(&db)?)?;
    let hwnd = window.hwnd();
    let (tx, rx) = mpsc::channel::<Value>();
    thread::spawn(move || {
        let emit = |v: Value| {
            let _ = proxy.send_event(v);
        };
        for req in rx {
            let result = (|| -> Result<()> {
                let ru = library::russian(&db)?;
                emit(json!({"ru":ru}));
                let path = req["path"].as_str().unwrap_or_default();
                match req["action"].as_str() {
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
                            emit(json!({"playing":true}));
                            let result =
                                player::play(&db, &media, req["restart"] == true, hwnd, |action| {
                                    emit(json!({"video":action}))
                                });
                            emit(json!({"playing":false}));
                            result?;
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
                library::scan(&db, emit)
            })();
            if let Err(e) = result {
                emit(json!({"error":format!("{e:#}")}));
            }
            emit(json!({"finished":true}));
        }
    });
    let mut context = WebContext::new(Some(library::home().join("WebView")));
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(include_str!("index.html"))
        .with_ipc_handler(move |req| {
            if let Ok(v) = serde_json::from_str(req.body()) {
                let _ = tx.send(v);
            }
        })
        .with_navigation_handler(|url| {
            url.starts_with("about:blank") || url.starts_with("data:text/html")
        })
        .build(&window)?;
    let mut playing = false;
    let mut closing = false;
    events.run(move |event, _, flow| {
        let _keep_alive = &tray;
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(data) => {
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
                        window.set_fullscreen(enter.then_some(Fullscreen::Borderless(None)));
                    }
                    video_window(hwnd, closing);
                    return;
                }
                if let Some(state) = data["playing"].as_bool() {
                    playing = state;
                    if playing {
                        let _ = view.focus_parent();
                        let _ = view.set_visible(false);
                        window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                    } else {
                        window.set_fullscreen(None);
                        let _ = view.set_visible(true);
                        let _ = view.focus();
                    }
                    if closing && !playing {
                        *flow = ControlFlow::Exit;
                    }
                    return;
                }
                let _ = view.evaluate_script(&format!("receive({data})"));
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if playing {
                    closing = true;
                    video_window(hwnd, true);
                } else {
                    *flow = ControlFlow::Exit
                }
            }
            _ => {}
        }
    })
}
