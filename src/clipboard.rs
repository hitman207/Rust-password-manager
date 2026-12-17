use std::thread::{self, JoinHandle};
use std::time::Duration;

pub trait Clipboard: Send {
    fn set_text(&mut self, text: &str) -> Result<(), String>;
}

pub struct ArboardClipboard {
    inner: arboard::Clipboard,
}

impl ArboardClipboard {
    pub fn new() -> Result<Self, String> {
        let inner = arboard::Clipboard::new().map_err(|e| e.to_string())?;
        Ok(Self { inner })
    }
}

impl Clipboard for ArboardClipboard {
    fn set_text(&mut self, text: &str) -> Result<(), String> {
        self.inner
            .set_text(text.to_string())
            .map_err(|e| e.to_string())
    }
}

pub fn copy_and_clear<C: Clipboard + 'static>(
    mut clipboard: C,
    value: String,
    delay: Duration,
) -> JoinHandle<()> {
    thread::spawn(move || {
        if clipboard.set_text(&value).is_ok() {
            thread::sleep(delay);
            let _ = clipboard.set_text("");
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[derive(Clone)]
    struct Fake {
        log: Arc<Mutex<Vec<String>>>,
    }

    impl Clipboard for Fake {
        fn set_text(&mut self, text: &str) -> Result<(), String> {
            self.log.lock().unwrap().push(text.to_string());
            Ok(())
        }
    }

    #[test]
    fn copy_sets_then_clears_in_one_thread() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let handle = copy_and_clear(
            Fake { log: log.clone() },
            "secret".into(),
            Duration::from_millis(20),
        );
        handle.join().unwrap();
        assert_eq!(
            *log.lock().unwrap(),
            vec!["secret".to_string(), String::new()]
        );
    }
}
