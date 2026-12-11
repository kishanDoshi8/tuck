//! The hidden popup's memory. The popup stays loaded while hidden so the
//! hotkey opens it at once; WebView2 can trim most of a hidden page's memory
//! and bring it back when it is shown again.

#![allow(unsafe_code)]

/// Asks WebView2 to use as little memory as it can (`low`, while the popup
/// is hidden), or to work normally again (before it shows). Best effort: an
/// older WebView2 runtime without this setting keeps working as before.
pub fn set_low_memory(window: &tauri::WebviewWindow, low: bool) {
    #[cfg(windows)]
    imp::set_low_memory(window, low);
    #[cfg(not(windows))]
    let _ = (window, low);
}

#[cfg(windows)]
mod imp {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        ICoreWebView2_19,
    };
    use windows::core::Interface;

    pub fn set_low_memory(window: &tauri::WebviewWindow, low: bool) {
        let level = if low {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        // Runs on the main thread, where the WebView2 objects live.
        let _ = window.with_webview(move |webview| {
            // SAFETY: `controller()` is Tauri's live WebView2 controller for
            // this window, used on the thread that owns it; the call returns
            // an error instead of a dangling object if the web view is gone.
            let Ok(core) = (unsafe { webview.controller().CoreWebView2() }) else {
                return;
            };
            // Runtimes before 1.0.2210 (2023) lack this interface: nothing to do.
            let Ok(core) = core.cast::<ICoreWebView2_19>() else {
                return;
            };
            // SAFETY: a valid interface obtained above, on its own thread,
            // with a level value defined by the WebView2 SDK.
            if let Err(error) = unsafe { core.SetMemoryUsageTargetLevel(level) } {
                crate::log::error(&format!("cannot set the popup's memory level: {error}"));
            }
        });
    }
}
