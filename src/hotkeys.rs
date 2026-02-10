use anyhow::Result;
use rdev::{listen, Event, EventType, Key};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::thread;

pub struct HotkeyManager {
    running: Arc<AtomicBool>,
    _handle: thread::JoinHandle<()>,
}

impl HotkeyManager {
    pub fn new<F>(toggle_callback: F) -> Result<Self>
    where
        F: Fn() + Send + Sync + 'static,
    {
        let running = Arc::new(AtomicBool::new(true));
        let running_clone = running.clone();
        let callback = Arc::new(toggle_callback);

        let handle = thread::spawn(move || {
            let mut f9_pressed = false;
            
            if let Err(error) = listen(move |event| {
                if !running_clone.load(Ordering::SeqCst) {
                    return;
                }

                match event.event_type {
                    EventType::KeyPress(key) => {
                        if key == Key::F9 {
                            f9_pressed = true;
                        }
                    }
                    EventType::KeyRelease(key) => {
                        if key == Key::F9 && f9_pressed {
                            f9_pressed = false;
                            // Execute callback in main thread context (safe because it's Arc<Fn>)
                            callback();
                        }
                    }
                    _ => {}
                }
            }) {
                eprintln!("Hotkey listener error: {:?}", error);
            }
        });

        Ok(Self {
            running,
            _handle: handle,
        })
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

impl Drop for HotkeyManager {
    fn drop(&mut self) {
        self.stop();
    }
}