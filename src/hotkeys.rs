use anyhow::Result;
use rdev::{listen, EventType, Key};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    ToggleCamera,
    MoveTop,
    MoveBottom,
    MoveLeft,
    MoveRight,
    MoveTopLeft,
    MoveTopRight,
    MoveBottomLeft,
    MoveBottomRight,
}

pub struct HotkeyManager {
    running: Arc<AtomicBool>,
    _handle: thread::JoinHandle<()>,
}

impl HotkeyManager {
    pub fn new<F>(callback: F) -> Result<Self>
    where
        F: Fn(HotkeyAction) + Send + Sync + 'static,
    {
        let running = Arc::new(AtomicBool::new(true));
        let running_clone = running.clone();
        let callback = Arc::new(callback);

        let handle = thread::spawn(move || {
            // Track key states to detect key release
            let mut f9_pressed = false;
            let mut ctrl_pressed = false;
            let mut alt_pressed = false;
            let mut up_pressed = false;
            let mut down_pressed = false;
            let mut left_pressed = false;
            let mut right_pressed = false;
            
            if let Err(error) = listen(move |event| {
                if !running_clone.load(Ordering::SeqCst) {
                    return;
                }

                match event.event_type {
                    EventType::KeyPress(key) => {
                        match key {
                            Key::F9 => f9_pressed = true,
                            Key::ControlLeft | Key::ControlRight => ctrl_pressed = true,
                            Key::Alt | Key::AltGr => alt_pressed = true,
                            Key::UpArrow => up_pressed = true,
                            Key::DownArrow => down_pressed = true,
                            Key::LeftArrow => left_pressed = true,
                            Key::RightArrow => right_pressed = true,
                            _ => {}
                        }
                    }
                    EventType::KeyRelease(key) => {
                        match key {
                            Key::F9 => {
                                if f9_pressed {
                                    f9_pressed = false;
                                    callback(HotkeyAction::ToggleCamera);
                                }
                            }
                            Key::UpArrow => {
                                if up_pressed && ctrl_pressed && alt_pressed {
                                    up_pressed = false;
                                    // Check for diagonal movement
                                    if left_pressed {
                                        callback(HotkeyAction::MoveTopLeft);
                                    } else if right_pressed {
                                        callback(HotkeyAction::MoveTopRight);
                                    } else {
                                        callback(HotkeyAction::MoveTop);
                                    }
                                }
                            }
                            Key::DownArrow => {
                                if down_pressed && ctrl_pressed && alt_pressed {
                                    down_pressed = false;
                                    // Check for diagonal movement
                                    if left_pressed {
                                        callback(HotkeyAction::MoveBottomLeft);
                                    } else if right_pressed {
                                        callback(HotkeyAction::MoveBottomRight);
                                    } else {
                                        callback(HotkeyAction::MoveBottom);
                                    }
                                }
                            }
                            Key::LeftArrow => {
                                if left_pressed && ctrl_pressed && alt_pressed {
                                    left_pressed = false;
                                    // Check for diagonal movement
                                    if up_pressed {
                                        callback(HotkeyAction::MoveTopLeft);
                                    } else if down_pressed {
                                        callback(HotkeyAction::MoveBottomLeft);
                                    } else {
                                        callback(HotkeyAction::MoveLeft);
                                    }
                                }
                            }
                            Key::RightArrow => {
                                if right_pressed && ctrl_pressed && alt_pressed {
                                    right_pressed = false;
                                    // Check for diagonal movement
                                    if up_pressed {
                                        callback(HotkeyAction::MoveTopRight);
                                    } else if down_pressed {
                                        callback(HotkeyAction::MoveBottomRight);
                                    } else {
                                        callback(HotkeyAction::MoveRight);
                                    }
                                }
                            }
                            Key::ControlLeft | Key::ControlRight => ctrl_pressed = false,
                            Key::Alt | Key::AltGr => alt_pressed = false,
                            _ => {}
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
