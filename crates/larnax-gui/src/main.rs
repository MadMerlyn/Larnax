//! Larnax: the desktop app.

// No console window behind the app in release builds on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// First, so its t! macro is in scope in every module after it.
#[macro_use]
mod i18n;

mod app;
mod goto;
mod pane;
mod rain;
mod saves;
mod search;
mod servers;
mod settings;
mod sound;
mod store;
mod theme;
mod updates;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Larnax")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([820.0, 520.0])
            // Matches larnax.desktop, so Linux desktops pair the window with it.
            .with_app_id("larnax")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-window.png"))
                    .expect("the window icon is a valid PNG"),
            ),
        ..Default::default()
    };
    eframe::run_native(
        "Larnax",
        options,
        Box::new(|cc| {
            #[cfg(windows)]
            set_windows_icons(cc);
            Ok(Box::new(app::App::new(cc)))
        }),
    )
}

/// Gives the window the icon built into larnax.exe, at the sizes Windows
/// asks for. winit sets only the small (title bar) icon from `with_icon`;
/// the taskbar and Alt+Tab use the big one, which egui never sets, so
/// without this they show a generic icon. The window class gets the icons
/// too (winit registers it without any), for docks and switchers that ask
/// the class rather than the window.
#[cfg(windows)]
fn set_windows_icons(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GCLP_HICON, GCLP_HICONSM, GetSystemMetrics, ICON_BIG, ICON_SMALL, IMAGE_ICON,
        LR_DEFAULTCOLOR, LoadImageW, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SendMessageW,
        SetClassLongPtrW, WM_SETICON,
    };

    let Ok(handle) = cc.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = win.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    // The icon resource winresource adds (build.rs): ID 1, passed the
    // MAKEINTRESOURCE way, as a number in a pointer.
    let icon_id: *const u16 = std::ptr::without_provenance(1);
    // SAFETY: plain Win32 calls with a live window handle; LoadImageW
    // returns null if the resource is missing, and the icon is then left as
    // winit set it. Icons loaded without LR_SHARED belong to us; they're
    // kept for the life of the window, as the window keeps using them.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        for (kind, class_slot, cx, cy) in [
            (ICON_BIG, GCLP_HICON, SM_CXICON, SM_CYICON),
            (ICON_SMALL, GCLP_HICONSM, SM_CXSMICON, SM_CYSMICON),
        ] {
            let icon = LoadImageW(
                module,
                icon_id,
                IMAGE_ICON,
                GetSystemMetrics(cx),
                GetSystemMetrics(cy),
                LR_DEFAULTCOLOR,
            );
            if !icon.is_null() {
                SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize);
                SetClassLongPtrW(hwnd, class_slot, icon as isize);
            }
        }
    }
}
