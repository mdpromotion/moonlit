use crate::icon;
use anyhow::Result;
use serde_json::{Value, json};
use std::sync::Arc;
use tao::event_loop::EventLoopProxy;
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};

pub fn create(proxy: EventLoopProxy<Value>, ru: bool) -> Result<TrayIcon> {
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
        .with_icon(tray_icon::Icon::from_rgba(icon::rgba(64), 64, 64)?)
        .build()?)
}
