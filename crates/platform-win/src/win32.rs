//! Isolated Win32 FFI wrappers for cursor position, clipboard sequence detection,
//! and simulated `Ctrl+C` capture.
//!
//! Every `unsafe` call in the entire Clair workspace is quarantined inside this file.

#![allow(unsafe_code)]

use std::mem::size_of;
use std::thread;
use std::time::Duration;

use clair_core::CoreError;

#[cfg(target_os = "windows")]
mod imp {
    use super::{CoreError, Duration, size_of, thread};
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_C, VK_CONTROL,
        VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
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

    /// Releases any held hotkey modifiers (`Alt`, `Shift`, `Win`, `Ctrl`) and injects a clean `Ctrl+C`.
    pub fn simulate_copy() -> Result<(), CoreError> {
        // When triggered via `Ctrl+Alt+T`, the user's fingers are typically still holding Ctrl+Alt.
        // Release modifiers first so the foreground app sees pure `Ctrl+C`, not `Ctrl+Alt+C`.
        let release_modifiers = [
            key_event(VK_MENU, KEYEVENTF_KEYUP),
            key_event(VK_LMENU, KEYEVENTF_KEYUP),
            key_event(VK_RMENU, KEYEVENTF_KEYUP),
            key_event(VK_SHIFT, KEYEVENTF_KEYUP),
            key_event(VK_LSHIFT, KEYEVENTF_KEYUP),
            key_event(VK_RSHIFT, KEYEVENTF_KEYUP),
            key_event(VK_LWIN, KEYEVENTF_KEYUP),
            key_event(VK_RWIN, KEYEVENTF_KEYUP),
            key_event(VK_CONTROL, KEYEVENTF_KEYUP),
        ];
        send_inputs(&release_modifiers)?;
        thread::sleep(Duration::from_millis(20));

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
    use super::CoreError;

    pub fn cursor_position() -> (i32, i32) {
        (240, 240)
    }

    pub fn clipboard_sequence_number() -> u32 {
        0
    }

    pub fn simulate_copy() -> Result<(), CoreError> {
        Err(CoreError::Platform(
            "Windows selection capture is only supported on Windows".to_owned(),
        ))
    }
}

pub use imp::{clipboard_sequence_number, cursor_position, simulate_copy};
