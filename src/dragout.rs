//! Dragging a file out of the window into another program (a DAW, Explorer…).
//!
//! We ask the Windows shell for the same data object Explorer uses when you drag a file
//! (`IShellItem` → `BHID_DataObject`), then run the drag with `SHDoDragDrop`, which also
//! supplies the default drop source and the drag image. To the DAW this is exactly like
//! dragging the file from Explorer, which every DAW accepts.

use std::path::Path;

#[derive(Debug, PartialEq)]
pub enum DragResult {
    Dropped,
    Canceled,
}

#[cfg(windows)]
pub fn drag_file(hwnd: isize, path: &Path) -> Result<DragResult, String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{DROPEFFECT_COPY, DROPEFFECT_NONE, IDropSource, OleInitialize};
    use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName, SHDoDragDrop};
    use windows::core::HSTRING;

    let path = std::fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
    // canonicalize gives a \\?\ path; the shell wants the plain form.
    let plain = path.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    unsafe {
        // winit already initialised OLE on this thread; this is a no-op then.
        let _ = OleInitialize(None);
        let item: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(plain.as_str()), None).map_err(|e| e.message())?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject).map_err(|e| e.message())?;
        let hwnd = HWND(hwnd as *mut core::ffi::c_void);
        // Copy only: a DAW must never be allowed to move our file away.
        match SHDoDragDrop(Some(hwnd), &data, None::<&IDropSource>, DROPEFFECT_COPY) {
            // Let go over our own window: nothing went anywhere.
            Ok(effect) if effect != DROPEFFECT_NONE && released_over(hwnd) => Ok(DragResult::Canceled),
            Ok(effect) if effect != DROPEFFECT_NONE => Ok(DragResult::Dropped),
            Ok(_) => Ok(DragResult::Canceled),
            // DRAGDROP_S_CANCEL comes back as success; a real failure is an error HRESULT.
            Err(e) if e.code().0 == 0x0004_0101 => Ok(DragResult::Canceled),
            Err(e) => Err(e.message()),
        }
    }
}

#[cfg(windows)]
fn released_over(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetCursorPos, WindowFromPoint};
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_err() {
            return false;
        }
        let under = WindowFromPoint(pt);
        !under.is_invalid() && GetAncestor(under, GA_ROOT) == hwnd
    }
}

/// Make Windows send the window a paint message. After a drag the event loop can sit idle
/// until the next input; a WM_PAINT wakes it so the result shows straight away.
#[cfg(windows)]
pub fn nudge_redraw(hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::InvalidateRect;
    unsafe {
        let _ = InvalidateRect(Some(HWND(hwnd as *mut core::ffi::c_void)), None, false);
    }
}

/// Use the icon embedded in the exe (resource 1) for the window's small and large icons,
/// sized for the window's DPI. Taskbar, Alt-Tab and the title bar all read these.
#[cfg(windows)]
pub fn set_window_icons(hwnd: isize) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, SendMessageW, WM_SETICON,
    };
    use windows::core::PCWSTR;
    unsafe {
        let hwnd = HWND(hwnd as *mut core::ffi::c_void);
        let Ok(module) = GetModuleHandleW(None) else { return };
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        for (which, base) in [(ICON_SMALL, 16), (ICON_BIG, 32)] {
            let px = base * dpi / 96;
            // MAKEINTRESOURCE(1)
            let id = PCWSTR(1usize as *const u16);
            if let Ok(icon) = LoadImageW(Some(module.into()), id, IMAGE_ICON, px, px, LR_DEFAULTCOLOR) {
                SendMessageW(hwnd, WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(icon.0 as isize)));
            }
        }
    }
}

#[cfg(not(windows))]
pub fn set_window_icons(_hwnd: isize) {}

#[cfg(not(windows))]
pub fn nudge_redraw(_hwnd: isize) {}

#[cfg(not(windows))]
pub fn drag_file(_hwnd: isize, _path: &Path) -> Result<DragResult, String> {
    Err("dragging out is only implemented on Windows".into())
}
