//! Windows OS integration: highlighted text selection capture (with RAII clipboard
//! preservation) and Windows Credential Manager secret storage.

pub mod clipboard;
pub mod screen;
pub mod secrets;
mod win32;

use std::thread;
use std::time::{Duration, Instant};

use clair_core::{CapturedSelection, CoreError, SelectionCapturer, validate_selection};

pub use screen::{
    CapturedMonitor, CroppedRegion, capture_active_monitor, crop_monitor_region,
    crop_monitor_region_to_png, encode_rgba_to_jpeg, encode_rgba_to_png,
};
pub use secrets::{
    CREDENTIAL_SERVICE, GEMINI_API_KEY_SECRET, GROQ_API_KEY_SECRET, WindowsSecretStore,
};

use crate::clipboard::{ClipboardGuard, SystemClipboard};

/// Windows implementation of [`SelectionCapturer`].
///
/// Captures whatever text is currently highlighted in the active foreground window by:
/// 1. Reading the cursor coordinates (`GetCursorPos`).
/// 2. Snapshotting the user's current clipboard inside an RAII [`ClipboardGuard`].
/// 3. Injecting a clean `Ctrl+C` (releasing held hotkey modifiers first).
/// 4. Polling `GetClipboardSequenceNumber` until the foreground app finishes copying.
/// 5. Validating the text against Clair's character guardrail (`validate_selection`).
/// 6. Restoring the user's original clipboard automatically when `ClipboardGuard` drops.
#[derive(Debug, Clone)]
pub struct WindowsSelectionCapturer {
    copy_timeout: Duration,
    poll_interval: Duration,
}

impl Default for WindowsSelectionCapturer {
    fn default() -> Self {
        Self {
            copy_timeout: Duration::from_millis(350),
            poll_interval: Duration::from_millis(15),
        }
    }
}

impl WindowsSelectionCapturer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl SelectionCapturer for WindowsSelectionCapturer {
    fn capture_selection(&self, max_chars: usize) -> Result<CapturedSelection, CoreError> {
        let (cursor_x, cursor_y) = win32::cursor_position();
        let clipboard = SystemClipboard::open()?;
        let mut guard = ClipboardGuard::snapshot(clipboard);

        let before_seq = win32::clipboard_sequence_number();
        win32::simulate_copy()?;

        let deadline = Instant::now() + self.copy_timeout;
        let mut updated = false;
        while Instant::now() < deadline {
            thread::sleep(self.poll_interval);
            if win32::clipboard_sequence_number() != before_seq {
                updated = true;
                break;
            }
        }

        if !updated {
            return Err(CoreError::EmptySelection);
        }

        // Small pause so the foreground app releases any transient clipboard handle before we read.
        thread::sleep(Duration::from_millis(10));
        let raw_text = guard.read_text()?.ok_or(CoreError::EmptySelection)?;
        let validated = validate_selection(&raw_text, max_chars)?;

        // Guard drops here, restoring the user's original clipboard automatically!
        Ok(CapturedSelection {
            text: validated,
            cursor_x,
            cursor_y,
        })
    }
}
