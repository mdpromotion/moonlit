use anyhow::Result;
use serde_json::{Value, json};
use std::sync::Arc;
use tao::{
    event_loop::EventLoopProxy,
    window::{Icon, Window},
};
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

fn pixels() -> Vec<u8> {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let dx = (x as f32 - 31.5).abs();
            let dy = (y as f32 - 31.5).abs();
            let corner = (dx - 17.).max(0.).powi(2) + (dy - 17.).max(0.).powi(2);
            let color = if corner > 210. {
                [0, 0, 0, 0]
            } else if x >= 21 && (x as f32) + dy * 1.6 < 51. {
                [250, 255, 255, 255]
            } else {
                [14, 184 - y as u8 / 2, 237, 255]
            };
            rgba.extend(color)
        }
    }
    rgba
}

pub fn create(window: &Window, proxy: EventLoopProxy<Value>, ru: bool) -> Result<TrayIcon> {
    window.set_window_icon(Some(Icon::from_rgba(pixels(), 64, 64)?));
    let menu = Menu::new();
    let open = MenuItem::new(
        if ru {
            "Открыть"
        } else {
            "Open Promotion Cinema"
        },
        true,
        None,
    );
    let exit = MenuItem::new(if ru { "Выйти" } else { "Exit" }, true, None);
    menu.append_items(&[&open, &exit])?;
    let quit = exit.id().clone();
    let clicks = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = proxy.send_event(json!({"tray":if event.id==quit{"exit"}else{"open"}}));
    })));
    TrayIconEvent::set_event_handler(Some(move |event| {
        if matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            let _ = clicks.send_event(json!({"tray":"open"}));
        }
    }));
    Ok(TrayIconBuilder::new()
        .with_tooltip("Promotion Cinema")
        .with_menu_on_left_click(false)
        .with_menu(Box::new(menu))
        .with_icon(tray_icon::Icon::from_rgba(pixels(), 64, 64)?)
        .build()?)
}
