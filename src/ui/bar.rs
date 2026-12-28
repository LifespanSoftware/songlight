//! Keeps the title bar dark. Windows draws its buttons to suit its own theme, so on a
//! light or coloured bar their hover colours can be too faint to see.
#[cfg(windows)]
pub fn darken() {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM};
    use windows::Win32::Graphics::Dwm::*;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::EnumThreadWindows;

    unsafe extern "system" fn each(w: HWND, _: LPARAM) -> BOOL {
        let colour = |c: eframe::egui::Color32| COLORREF(u32::from_le_bytes([c.r(), c.g(), c.b(), 0])).0;
        // Older versions of Windows don't know the last two, and ignore them.
        for (what, value) in [(DWMWA_USE_IMMERSIVE_DARK_MODE, 1), (DWMWA_CAPTION_COLOR, colour(super::PANEL)), (DWMWA_TEXT_COLOR, colour(super::TEXT))] {
            let _ = DwmSetWindowAttribute(w, what, &value as *const u32 as *const _, 4);
        }
        true.into()
    }
    // The window and the second screen both belong to this thread.
    let _ = unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(each), LPARAM(0)) };
}

#[cfg(not(windows))]
pub fn darken() {}
