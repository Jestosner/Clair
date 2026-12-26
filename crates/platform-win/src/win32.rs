//! Isolated Win32 FFI wrappers for cursor position, clipboard sequence detection,
//! simulated `Ctrl+C` capture, and active-monitor GDI screenshot capture.
//!
//! Every `unsafe` call in the entire Clair workspace is quarantined inside this file.

#![allow(unsafe_code)]

use std::mem::size_of;
use std::thread;
use std::time::Duration;

use clair_core::CoreError;

/// Raw captured RGBA pixel buffer for a physical Windows monitor rectangle.
#[derive(Debug, Clone)]
pub struct RawMonitorCapture {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ptr::null_mut;

    use super::{CoreError, Duration, RawMonitorCapture, size_of, thread};
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
        CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits,
        GetMonitorInfoW, HDC, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
        RGBQUAD, ReleaseDC, SRCCOPY, SelectObject,
    };
    use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
        SendInput, VK_C, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU,
        VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    /// Returns the current physical cursor position `(x, y)` on the virtual desktop.
    pub fn cursor_position() -> (i32, i32) {
        let mut pt = POINT { x: 0, y: 0 };
        // SAFETY: `pt` is a valid mutable stack-allocated `POINT` passed by pointer to Win32.
        let ok = unsafe { GetCursorPos(&raw mut pt) };
        if ok != 0 { (pt.x, pt.y) } else { (240, 240) }
    }

    /// Returns Windows' monotonic clipboard revision counter (increments on every clipboard write).
    pub fn clipboard_sequence_number() -> u32 {
        // SAFETY: `GetClipboardSequenceNumber` takes no pointers and is thread-safe.
        unsafe { GetClipboardSequenceNumber() }
    }

    fn monitor_rect_at(cursor_x: i32, cursor_y: i32) -> Result<RECT, CoreError> {
        let pt = POINT {
            x: cursor_x,
            y: cursor_y,
        };
        // SAFETY: `MonitorFromPoint` takes a by-value `POINT` and flag.
        let hmonitor = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
        if hmonitor.is_null() {
            return Err(CoreError::Platform(
                "could not locate active Windows display for screen capture".to_owned(),
            ));
        }

        let mut monitor_info = MONITORINFO {
            cbSize: u32::try_from(size_of::<MONITORINFO>()).unwrap_or(40),
            rcMonitor: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rcWork: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dwFlags: 0,
        };
        // SAFETY: `monitor_info.cbSize` is initialized and pointer is valid for `MONITORINFO`.
        let info_ok = unsafe { GetMonitorInfoW(hmonitor, &raw mut monitor_info) };
        if info_ok == 0 {
            return Err(CoreError::Platform(
                "failed to query active Windows monitor dimensions".to_owned(),
            ));
        }

        Ok(monitor_info.rcMonitor)
    }

    /// Captures the physical pixel rectangle of the monitor containing `(cursor_x, cursor_y)`
    /// as an opaque top-down RGBA8 buffer.
    pub fn capture_monitor_at(
        cursor_x: i32,
        cursor_y: i32,
    ) -> Result<RawMonitorCapture, CoreError> {
        let rect = monitor_rect_at(cursor_x, cursor_y)?;
        let width_i32 = rect.right - rect.left;
        let height_i32 = rect.bottom - rect.top;
        let (Ok(width), Ok(height)) = (u32::try_from(width_i32), u32::try_from(height_i32)) else {
            return Err(CoreError::Platform(
                "active Windows monitor reported invalid dimensions".to_owned(),
            ));
        };
        if width == 0 || height == 0 {
            return Err(CoreError::Platform(
                "active Windows monitor reported zero size".to_owned(),
            ));
        }

        // SAFETY: `GetDC(null_mut())` acquires the virtual screen device context; released by guard.
        let screen_dc = unsafe { GetDC(null_mut()) };
        if screen_dc.is_null() {
            return Err(CoreError::Platform(
                "failed to acquire Windows desktop DC for screen capture".to_owned(),
            ));
        }
        let _screen_dc_guard = ScreenDcGuard(screen_dc);

        // SAFETY: `screen_dc` is a valid HDC; memory DC is freed by guard.
        let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
        if mem_dc.is_null() {
            return Err(CoreError::Platform(
                "failed to create compatible memory DC for screen capture".to_owned(),
            ));
        }
        let _mem_dc_guard = MemDcGuard(mem_dc);

        // SAFETY: `screen_dc` is valid and `width_i32`/`height_i32` are positive.
        let bitmap = unsafe { CreateCompatibleBitmap(screen_dc, width_i32, height_i32) };
        if bitmap.is_null() {
            return Err(CoreError::Platform(
                "failed to allocate screen capture bitmap".to_owned(),
            ));
        }
        let _bitmap_guard = ObjectGuard(bitmap);

        // SAFETY: `mem_dc` and `bitmap` are valid; old object is restored by guard before deletion.
        let old_obj = unsafe { SelectObject(mem_dc, bitmap) };
        let _select_guard = SelectGuard { mem_dc, old_obj };

        // SAFETY: Both DCs are valid and destination bitmap matches `width_i32 x height_i32`.
        let blt_ok = unsafe {
            BitBlt(
                mem_dc,
                0,
                0,
                width_i32,
                height_i32,
                screen_dc,
                rect.left,
                rect.top,
                SRCCOPY | CAPTUREBLT,
            )
        };
        if blt_ok == 0 {
            return Err(CoreError::Platform(
                "Windows screen capture (BitBlt) failed".to_owned(),
            ));
        }

        let mut bmi = top_down_bgra_bitmap_info(width_i32, height_i32);

        let byte_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| CoreError::Platform("screen buffer size overflow".to_owned()))?;
        let mut pixels = vec![0u8; byte_len];

        // SAFETY: `pixels` holds exactly `width * height * 4` bytes matching 32-bit `bmi`.
        let lines = unsafe {
            GetDIBits(
                mem_dc,
                bitmap,
                0,
                height,
                pixels.as_mut_ptr().cast(),
                &raw mut bmi,
                DIB_RGB_COLORS,
            )
        };
        if lines == 0 {
            return Err(CoreError::Platform(
                "failed to copy screen capture pixels (GetDIBits)".to_owned(),
            ));
        }

        // Convert Windows BGRA scanlines into opaque RGBA8 in place.
        for px in pixels.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            px[3] = 255;
        }

        Ok(RawMonitorCapture {
            x: rect.left,
            y: rect.top,
            width,
            height,
            rgba: pixels,
        })
    }

    fn top_down_bgra_bitmap_info(width: i32, height: i32) -> BITMAPINFO {
        BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).unwrap_or(40),
                biWidth: width,
                // Negative height requests top-down scanlines so row 0 is the top edge.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [RGBQUAD {
                rgbBlue: 0,
                rgbGreen: 0,
                rgbRed: 0,
                rgbReserved: 0,
            }],
        }
    }

    struct ScreenDcGuard(HDC);
    impl Drop for ScreenDcGuard {
        fn drop(&mut self) {
            // SAFETY: `self.0` came from `GetDC(null_mut())` and is released once.
            unsafe {
                let _ = ReleaseDC(null_mut(), self.0);
            }
        }
    }

    struct MemDcGuard(HDC);
    impl Drop for MemDcGuard {
        fn drop(&mut self) {
            // SAFETY: `self.0` came from `CreateCompatibleDC` and is deleted after bitmap restore.
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }

    struct ObjectGuard(HGDIOBJ);
    impl Drop for ObjectGuard {
        fn drop(&mut self) {
            // SAFETY: `self.0` is an owned GDI bitmap handle unselected before drop.
            unsafe {
                let _ = DeleteObject(self.0);
            }
        }
    }

    struct SelectGuard {
        mem_dc: HDC,
        old_obj: HGDIOBJ,
    }
    impl Drop for SelectGuard {
        fn drop(&mut self) {
            if !self.old_obj.is_null() {
                // SAFETY: Restores the original bitmap into `mem_dc` before `ObjectGuard` deletes ours.
                unsafe {
                    let _ = SelectObject(self.mem_dc, self.old_obj);
                }
            }
        }
    }

    /// Releases any held hotkey modifiers (`Alt`, `Shift`, `Win`, `Ctrl`) and injects a clean `Ctrl+C`.
    pub fn simulate_copy() -> Result<(), CoreError> {
        // When triggered via `Ctrl+Alt+T`, the user's fingers are typically still holding Ctrl+Alt.
        // Release modifiers first so the foreground app sees pure `Ctrl+C`, not `Ctrl+Alt+C`.
        let release_modifiers = [
            key_event(VK_MENU, KEYEVENTF_KEYUP),
            key_event(VK_LMENU, KEYEVENTF_KEYUP),
            key_event(VK_RMENU, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY),
            key_event(VK_SHIFT, KEYEVENTF_KEYUP),
            key_event(VK_LSHIFT, KEYEVENTF_KEYUP),
            key_event(VK_RSHIFT, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY),
            key_event(VK_LWIN, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY),
            key_event(VK_RWIN, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY),
            key_event(VK_CONTROL, KEYEVENTF_KEYUP),
            key_event(VK_LCONTROL, KEYEVENTF_KEYUP),
            key_event(VK_RCONTROL, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY),
        ];
        send_inputs(&release_modifiers)?;
        thread::sleep(Duration::from_millis(30));

        let copy_sequence = [
            key_event(VK_CONTROL, 0),
            key_event(VK_C, 0),
            key_event(VK_C, KEYEVENTF_KEYUP),
            key_event(VK_CONTROL, KEYEVENTF_KEYUP),
        ];
        send_inputs(&copy_sequence)
    }

    fn key_event(vk: u16, flags: u32) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send_inputs(inputs: &[INPUT]) -> Result<(), CoreError> {
        let count = u32::try_from(inputs.len()).unwrap_or(0);
        let struct_size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
        // SAFETY: `inputs.as_ptr()` points to `count` initialized `INPUT` structs of `size_of::<INPUT>()`.
        let sent = unsafe { SendInput(count, inputs.as_ptr(), struct_size) };
        if sent == 0 {
            return Err(CoreError::Platform(
                "Windows SendInput was blocked (target window may be running elevated as Administrator)"
                    .to_owned(),
            ));
        }
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::{CoreError, RawMonitorCapture};

    pub fn cursor_position() -> (i32, i32) {
        (240, 240)
    }

    pub fn clipboard_sequence_number() -> u32 {
        0
    }

    pub fn capture_monitor_at(
        _cursor_x: i32,
        _cursor_y: i32,
    ) -> Result<RawMonitorCapture, CoreError> {
        Err(CoreError::Platform(
            "Windows screen capture is only supported on Windows".to_owned(),
        ))
    }

    pub fn simulate_copy() -> Result<(), CoreError> {
        Err(CoreError::Platform(
            "Windows selection capture is only supported on Windows".to_owned(),
        ))
    }
}

pub use imp::{capture_monitor_at, clipboard_sequence_number, cursor_position, simulate_copy};
