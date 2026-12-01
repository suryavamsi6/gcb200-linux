use std::error::Error;
use std::sync::{Arc, Mutex};

use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use zgx_desktop::WindowHandle;

const OPEN_ID: &str = "gcb200-open";
const EXIT_ID: &str = "gcb200-exit";
const TRAY_GUID: u128 = 0x8f6ab0214d984318a823d22974349295;

type SharedWindow = Arc<Mutex<WindowHandle>>;

pub struct Tray {
    _icon: TrayIcon,
    _menu: Menu,
    _open: MenuItem,
    _exit: MenuItem,
}

pub fn install(window: WindowHandle) -> Result<Tray, Box<dyn Error>> {
    let window = Arc::new(Mutex::new(window));
    install_handlers(window.clone());

    let open = MenuItem::with_id(OPEN_ID, "Open GCB200", true, None);
    let exit = MenuItem::with_id(EXIT_ID, "Exit", true, None);
    let menu = Menu::with_items(&[&open, &exit])?;
    let icon = TrayIconBuilder::new()
        .with_id("gcb200")
        .with_guid(TRAY_GUID)
        .with_menu(Box::new(menu.clone()))
        .with_menu_on_left_click(false)
        .with_tooltip("GCB200 GPU bracket controller")
        .with_icon(make_icon()?)
        .build()?;

    Ok(Tray {
        _icon: icon,
        _menu: menu,
        _open: open,
        _exit: exit,
    })
}

fn install_handlers(window: SharedWindow) {
    let click_window = window.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        let activate = matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            }
        );
        if activate {
            show(&click_window);
        }
    }));

    MenuEvent::set_event_handler(Some(Arc::new(move |event| match event.id().0.as_str() {
        OPEN_ID => show(&window),
        EXIT_ID => {
            if let Ok(window) = window.lock() {
                window.close();
            }
        }
        _ => {}
    })));
}

fn show(window: &SharedWindow) {
    crate::win32::remove_from_taskbar_soon("GCB200");
    if let Ok(window) = window.lock() {
        window.set_visible(true);
        window.set_minimized(false);
        window.request_focus();
        window.wake();
    }
}

fn make_icon() -> Result<Icon, tray_icon::BadIcon> {
    const SIZE: usize = 32;
    let mut rgba = vec![0_u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let xf = x as f32 + 0.5;
            let yf = y as f32 + 0.5;
            let outer = (xf - 16.).hypot(yf - 16.) <= 15.5;
            let tube = (14..18).contains(&x) && (7..23).contains(&y);
            let bulb = (xf - 16.).hypot(yf - 23.) <= 5.5;
            let offset = (y * SIZE + x) * 4;
            if outer {
                rgba[offset..offset + 4].copy_from_slice(&[11, 15, 20, 255]);
            }
            if outer && (tube || bulb) {
                rgba[offset..offset + 4].copy_from_slice(&[56, 189, 248, 255]);
            }
        }
    }
    Icon::from_rgba(rgba, SIZE as u32, SIZE as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_icon_has_valid_dimensions() {
        assert!(make_icon().is_ok());
    }
}
