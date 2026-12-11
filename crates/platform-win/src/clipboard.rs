use clair_core::CoreError;

/// Minimal clipboard abstraction so our RAII [`ClipboardGuard`] can be unit-tested
/// deterministically without touching the developer's live OS clipboard.
pub trait ClipboardAccess {
    fn get_text(&mut self) -> Result<Option<String>, CoreError>;
    fn set_text(&mut self, text: &str) -> Result<(), CoreError>;
    fn clear(&mut self) -> Result<(), CoreError>;
}

/// Real OS clipboard adapter backed by `arboard`.
pub struct SystemClipboard {
    inner: arboard::Clipboard,
}

impl SystemClipboard {
    pub fn open() -> Result<Self, CoreError> {
        let inner = arboard::Clipboard::new()
            .map_err(|err| CoreError::Platform(format!("failed to open OS clipboard: {err}")))?;
        Ok(Self { inner })
    }
}

impl ClipboardAccess for SystemClipboard {
    fn get_text(&mut self) -> Result<Option<String>, CoreError> {
        match self.inner.get_text() {
            Ok(text) => Ok(Some(text)),
            Err(arboard::Error::ContentNotAvailable) => Ok(None),
            Err(err) => Err(CoreError::Platform(format!(
                "failed to read OS clipboard text: {err}"
            ))),
        }
    }

    fn set_text(&mut self, text: &str) -> Result<(), CoreError> {
        self.inner
            .set_text(text.to_owned())
            .map_err(|err| CoreError::Platform(format!("failed to write OS clipboard: {err}")))
    }

    fn clear(&mut self) -> Result<(), CoreError> {
        self.inner
            .clear()
            .map_err(|err| CoreError::Platform(format!("failed to clear OS clipboard: {err}")))
    }
}

/// RAII guard that snapshots the user's current clipboard text and guarantees it is
/// restored when the guard drops — even if selection capture errors out early.
pub struct ClipboardGuard<C: ClipboardAccess> {
    clipboard: C,
    previous_text: Option<String>,
}

impl<C: ClipboardAccess> ClipboardGuard<C> {
    pub fn snapshot(mut clipboard: C) -> Self {
        let previous_text = clipboard.get_text().ok().flatten();
        Self {
            clipboard,
            previous_text,
        }
    }

    pub fn read_text(&mut self) -> Result<Option<String>, CoreError> {
        self.clipboard.get_text()
    }
}

impl<C: ClipboardAccess> Drop for ClipboardGuard<C> {
    fn drop(&mut self) {
        if let Some(previous) = &self.previous_text {
            let _ = self.clipboard.set_text(previous);
        } else {
            let _ = self.clipboard.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    struct MockClipboard(Rc<RefCell<Option<String>>>);

    impl ClipboardAccess for MockClipboard {
        fn get_text(&mut self) -> Result<Option<String>, CoreError> {
            Ok(self.0.borrow().clone())
        }

        fn set_text(&mut self, text: &str) -> Result<(), CoreError> {
            *self.0.borrow_mut() = Some(text.to_owned());
            Ok(())
        }

        fn clear(&mut self) -> Result<(), CoreError> {
            *self.0.borrow_mut() = None;
            Ok(())
        }
    }

    #[test]
    fn clipboard_guard_restores_previous_text_even_after_early_error() {
        let state = Rc::new(RefCell::new(Some("original user clip".to_owned())));

        let result: Result<(), CoreError> = {
            let mut guard = ClipboardGuard::snapshot(MockClipboard(Rc::clone(&state)));
            // Simulate foreground app overwriting the clipboard after Ctrl+C.
            *state.borrow_mut() = Some("poser un lapin".to_owned());
            assert_eq!(
                guard.read_text().expect("read"),
                Some("poser un lapin".to_owned())
            );
            // Force an early error return to prove Drop still restores the clipboard!
            Err(CoreError::EmptySelection)
        };

        assert_eq!(result, Err(CoreError::EmptySelection));
        assert_eq!(state.borrow().as_deref(), Some("original user clip"));
    }

    #[test]
    fn clipboard_guard_clears_clipboard_when_initially_empty() {
        let state = Rc::new(RefCell::new(None));
        {
            let _guard = ClipboardGuard::snapshot(MockClipboard(Rc::clone(&state)));
            *state.borrow_mut() = Some("temporary selection".to_owned());
        }
        assert_eq!(*state.borrow(), None);
    }
}
