//! A notification of the system about finished downloads, for a person who looks elsewhere.

use tauri::{AppHandle, Manager, WebviewWindow};

/// Show it unless the window of the app is in front. A click brings the window there.
#[tauri::command]
pub async fn notify(app: AppHandle, title: String, text: String) -> Result<(), String> {
    let Some(window) = app.get_webview_window("main") else { return Ok(()) };
    if is_in_front(&window) {
        return Ok(());
    }
    show(&app, &title, &text, move || {
        let _ = window.unminimize();
        let _ = window.set_focus();
    })
}

/// `is_focused` says no as soon as the page inside the window has the keyboard.
#[cfg(windows)]
fn is_in_front(window: &WebviewWindow) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    // SAFETY: it only asks, and an empty answer is no window of ours.
    let front = unsafe { GetForegroundWindow() };
    window.hwnd().is_ok_and(|ours| ours.0 == front)
}

#[cfg(not(windows))]
fn is_in_front(window: &WebviewWindow) -> bool {
    window.is_focused().unwrap_or(false)
}

#[cfg(windows)]
fn show(app: &AppHandle, title: &str, text: &str, clicked: impl Fn() + Send + 'static) -> Result<(), String> {
    use tauri_winrt_notification::Toast;

    // The shortcut made by the installer gives the identifier a name and an icon. Windows
    // would show the bare identifier for a portable copy, so that one uses the name itself.
    let config = app.config();
    let name = config.product_name.as_deref().unwrap_or_default();
    let known = cfg!(debug_assertions) || crate::update::is_installed();
    Toast::new(if known { &config.identifier } else { name })
        .title(title)
        .text1(text)
        .on_activated(move |_| {
            clicked();
            Ok(())
        })
        .show()
        .map_err(|e| format!("Oznámenie sa nepodarilo zobraziť: {e}"))
}

/// A click brings the app to the front by itself. macOS asks for permission the first time,
/// and when the answer is no, nothing is shown.
#[cfg(target_os = "macos")]
fn show(_app: &AppHandle, title: &str, text: &str, _clicked: impl Fn() + Send + 'static) -> Result<(), String> {
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNMutableNotificationContent, UNNotificationRequest, UNUserNotificationCenter,
    };

    // The system ends a program that asks for this from outside of an .app, such as one in
    // development.
    let bundled = std::env::current_exe().is_ok_and(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS/"));
    if !bundled {
        return Ok(());
    }
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(text));
    // The same name for all, so a newer one replaces the older.
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str("downloads"), &content, None);
    let answered = RcBlock::new(move |allowed: Bool, _: *mut NSError| {
        if allowed.as_bool() {
            UNUserNotificationCenter::currentNotificationCenter().addNotificationRequest_withCompletionHandler(&request, None);
        }
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &answered);
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn show(_app: &AppHandle, _title: &str, _text: &str, _clicked: impl Fn() + Send + 'static) -> Result<(), String> {
    Ok(())
}
