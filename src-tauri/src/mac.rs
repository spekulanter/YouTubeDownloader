//! The menu at the top of the screen, which only macOS has.

use tauri::{
    menu::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem as Ready, Submenu, WINDOW_SUBMENU_ID},
    AppHandle, Manager, RunEvent, Wry,
};

use crate::DownloadState;

const QUIT: &str = "quit";

/// The ready-made item for quitting ends the app at once, also in the middle of a download,
/// so there is an own one. Without the items for editing, Cmd+C and Cmd+V would do nothing.
pub fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let about = AboutMetadata { version: Some(app.package_info().version.to_string()), ..Default::default() };
    let line = || Ready::separator(app);
    Menu::with_items(app, &[
        &Submenu::with_items(app, "YouTube Downloader", true, &[
            &Ready::about(app, Some("O aplikácii YouTube Downloader"), Some(about))?,
            &line()?,
            &Ready::hide(app, Some("Skryť YouTube Downloader"))?,
            &Ready::hide_others(app, Some("Skryť ostatné"))?,
            &Ready::show_all(app, Some("Zobraziť všetko"))?,
            &line()?,
            &MenuItem::with_id(app, QUIT, "Ukončiť YouTube Downloader", true, Some("Cmd+Q"))?,
        ])?,
        &Submenu::with_items(app, "Upraviť", true, &[
            &Ready::undo(app, Some("Späť"))?,
            &Ready::redo(app, Some("Znova"))?,
            &line()?,
            &Ready::cut(app, Some("Vystrihnúť"))?,
            &Ready::copy(app, Some("Kopírovať"))?,
            &Ready::paste(app, Some("Vložiť"))?,
            &Ready::select_all(app, Some("Vybrať všetko"))?,
        ])?,
        &Submenu::with_id_and_items(app, WINDOW_SUBMENU_ID, "Okno", true, &[
            &Ready::minimize(app, Some("Minimalizovať"))?,
            &Ready::maximize(app, Some("Zväčšiť"))?,
            &Ready::fullscreen(app, Some("Na celú obrazovku"))?,
            &line()?,
            &Ready::close_window(app, Some("Zavrieť okno"))?,
        ])?,
    ])
}

/// Quitting goes the same way as the red button, so the window can ask about its downloads.
pub fn chosen(app: &AppHandle, event: MenuEvent) {
    if event.id().as_ref() != QUIT {
        return;
    }
    let Some(window) = app.get_webview_window("main") else { return app.exit(0) };
    if !app.state::<DownloadState>().jobs().is_empty() {
        // The question would stay hidden in the Dock.
        show_window(app);
    }
    let _ = window.close();
}

/// A click on the icon in the Dock or on a notification.
pub fn happened(app: &AppHandle, event: RunEvent) {
    if let RunEvent::Reopen { .. } = event {
        show_window(app);
    }
}

fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}
