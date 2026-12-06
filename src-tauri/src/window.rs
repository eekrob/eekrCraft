use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use tauri::{
    AppHandle, Emitter, Manager, State, WebviewWindow, Window, WindowEvent,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

#[derive(Default)]
pub struct DesktopWindow {
    tray: AtomicBool,
    last_view: AtomicU8,
    wallpaper_visible: AtomicBool,
}

impl DesktopWindow {
    pub fn set_tray(&self, enabled: bool) {
        self.tray.store(enabled, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, Serialize)]
pub struct WindowStatus {
    maximized: bool,
    fullscreen: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    ToggleFullscreen,
    ExitFullscreen,
    Close,
}

#[tauri::command]
pub fn window_status(window: WebviewWindow) -> Result<WindowStatus, String> {
    Ok(WindowStatus {
        maximized: window.is_maximized().map_err(|error| error.to_string())?,
        fullscreen: window.is_fullscreen().map_err(|error| error.to_string())?,
    })
}

#[tauri::command]
pub fn window_action(
    window: WebviewWindow,
    desktop: State<'_, DesktopWindow>,
    action: WindowAction,
) -> Result<WindowStatus, String> {
    let status = window_status(window.clone())?;
    match action {
        WindowAction::Minimize if desktop.tray.load(Ordering::Relaxed) => window.hide(),
        WindowAction::Minimize => window.minimize(),
        WindowAction::ToggleMaximize if status.fullscreen => window.set_fullscreen(false),
        WindowAction::ToggleMaximize if status.maximized => window.unmaximize(),
        WindowAction::ToggleMaximize => window.maximize(),
        WindowAction::ToggleFullscreen => window.set_fullscreen(!status.fullscreen),
        WindowAction::ExitFullscreen => window.set_fullscreen(false),
        WindowAction::Close => {
            window.close().map_err(|error| error.to_string())?;
            return Ok(status);
        }
    }
    .map_err(|error| error.to_string())?;
    if matches!(action, WindowAction::Minimize) {
        notify_wallpaper(&window, &desktop, false);
    }
    window_status(window)
}

fn notify_wallpaper(window: &impl Emitter<tauri::Wry>, desktop: &DesktopWindow, visible: bool) {
    if desktop.wallpaper_visible.swap(visible, Ordering::Relaxed) != visible {
        let _ = window.emit("launcher-wallpaper-visibility", visible);
    }
}

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        if let Some(desktop) = app.try_state::<DesktopWindow>() {
            notify_wallpaper(&window, &desktop, true);
        }
    }
}

pub fn install_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Открыть eekrCraft", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let mut tray = TrayIconBuilder::with_id("launcher")
        .menu(&menu)
        .tooltip("eekrCraft")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn handle_event(window: &Window, event: &WindowEvent) {
    let Some(desktop) = window.try_state::<DesktopWindow>() else {
        return;
    };
    if window.label() == "main"
        && matches!(event, WindowEvent::Resized(_) | WindowEvent::Focused(_))
        && let (Ok(visible), Ok(minimized)) = (window.is_visible(), window.is_minimized())
    {
        notify_wallpaper(window, &desktop, visible && !minimized);
    }
    match event {
        WindowEvent::CloseRequested { api, .. } if desktop.tray.load(Ordering::Relaxed) => {
            if window.hide().is_ok() {
                if window.label() == "main" {
                    notify_wallpaper(window, &desktop, false);
                }
                api.prevent_close();
            }
        }
        WindowEvent::Resized(_) => {
            if let (Ok(maximized), Ok(fullscreen)) = (window.is_maximized(), window.is_fullscreen())
            {
                let view = u8::from(maximized) | (u8::from(fullscreen) << 1);
                if desktop.last_view.swap(view, Ordering::Relaxed) != view {
                    let _ = window.emit(
                        "launcher-window-changed",
                        WindowStatus {
                            maximized,
                            fullscreen,
                        },
                    );
                }
            }
        }
        _ => {}
    }
}
