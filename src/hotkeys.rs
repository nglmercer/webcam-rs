use anyhow::Result;
use log::{debug, error, info, warn};
use rdev::{listen, EventType, Key};
use std::collections::HashMap;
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

/// Represents a parsed hotkey combination
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Hotkey {
    key: Key,
    ctrl: bool,
    alt: bool,
    shift: bool,
    super_key: bool, // Windows/Meta key
}

impl Hotkey {
    /// Parse a hotkey string like "Ctrl+Alt+Up" or "F9" into a Hotkey struct
    fn parse(s: &str) -> Option<Self> {
        let parts: Vec<&str> = s.split('+').map(|p| p.trim()).collect();
        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut super_key = false;
        let mut key = None;

        for part in parts {
            match part.to_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" => alt = true,
                "shift" => shift = true,
                "super" | "meta" | "win" | "windows" => super_key = true,
                // Arrow keys
                "up" | "uparrow" => key = Some(Key::UpArrow),
                "down" | "downarrow" => key = Some(Key::DownArrow),
                "left" | "leftarrow" => key = Some(Key::LeftArrow),
                "right" | "rightarrow" => key = Some(Key::RightArrow),
                // Function keys
                "f1" => key = Some(Key::F1),
                "f2" => key = Some(Key::F2),
                "f3" => key = Some(Key::F3),
                "f4" => key = Some(Key::F4),
                "f5" => key = Some(Key::F5),
                "f6" => key = Some(Key::F6),
                "f7" => key = Some(Key::F7),
                "f8" => key = Some(Key::F8),
                "f9" => key = Some(Key::F9),
                "f10" => key = Some(Key::F10),
                "f11" => key = Some(Key::F11),
                "f12" => key = Some(Key::F12),
                // Special keys
                "home" => key = Some(Key::Home),
                "end" => key = Some(Key::End),
                "pageup" | "page_up" => key = Some(Key::PageUp),
                "pagedown" | "page_down" => key = Some(Key::PageDown),
                "escape" | "esc" => key = Some(Key::Escape),
                "tab" => key = Some(Key::Tab),
                "space" => key = Some(Key::Space),
                "enter" | "return" => key = Some(Key::Return),
                "backspace" => key = Some(Key::Backspace),
                "delete" => key = Some(Key::Delete),
                "insert" => key = Some(Key::Insert),
                // Letters
                "a" => key = Some(Key::KeyA),
                "b" => key = Some(Key::KeyB),
                "c" => key = Some(Key::KeyC),
                "d" => key = Some(Key::KeyD),
                "e" => key = Some(Key::KeyE),
                "f" => key = Some(Key::KeyF),
                "g" => key = Some(Key::KeyG),
                "h" => key = Some(Key::KeyH),
                "i" => key = Some(Key::KeyI),
                "j" => key = Some(Key::KeyJ),
                "k" => key = Some(Key::KeyK),
                "l" => key = Some(Key::KeyL),
                "m" => key = Some(Key::KeyM),
                "n" => key = Some(Key::KeyN),
                "o" => key = Some(Key::KeyO),
                "p" => key = Some(Key::KeyP),
                "q" => key = Some(Key::KeyQ),
                "r" => key = Some(Key::KeyR),
                "s" => key = Some(Key::KeyS),
                "t" => key = Some(Key::KeyT),
                "u" => key = Some(Key::KeyU),
                "v" => key = Some(Key::KeyV),
                "w" => key = Some(Key::KeyW),
                "x" => key = Some(Key::KeyX),
                "y" => key = Some(Key::KeyY),
                "z" => key = Some(Key::KeyZ),
                // Numbers
                "0" => key = Some(Key::Num0),
                "1" => key = Some(Key::Num1),
                "2" => key = Some(Key::Num2),
                "3" => key = Some(Key::Num3),
                "4" => key = Some(Key::Num4),
                "5" => key = Some(Key::Num5),
                "6" => key = Some(Key::Num6),
                "7" => key = Some(Key::Num7),
                "8" => key = Some(Key::Num8),
                "9" => key = Some(Key::Num9),
                _ => {
                    warn!("Unknown key in hotkey: {}", part);
                    return None;
                }
            }
        }

        key.map(|k| Hotkey {
            key: k,
            ctrl,
            alt,
            shift,
            super_key,
        })
    }
}

pub struct HotkeyManager {
    running: Arc<AtomicBool>,
    _handle: thread::JoinHandle<()>,
}

impl HotkeyManager {
    pub fn new<F>(callback: F, hotkey_config: HashMap<String, String>) -> Result<Self>
    where
        F: Fn(HotkeyAction) + Send + Sync + 'static,
    {
        let running = Arc::new(AtomicBool::new(true));
        let running_clone = running.clone();
        let callback = Arc::new(callback);

        // Parse hotkeys from config
        let mut hotkeys: HashMap<Hotkey, HotkeyAction> = HashMap::new();

        // Map config action names to HotkeyAction enum
        let action_map: HashMap<&str, HotkeyAction> = [
            ("toggle_camera", HotkeyAction::ToggleCamera),
            ("move_top", HotkeyAction::MoveTop),
            ("move_bottom", HotkeyAction::MoveBottom),
            ("move_left", HotkeyAction::MoveLeft),
            ("move_right", HotkeyAction::MoveRight),
            ("move_top_left", HotkeyAction::MoveTopLeft),
            ("move_top_right", HotkeyAction::MoveTopRight),
            ("move_bottom_left", HotkeyAction::MoveBottomLeft),
            ("move_bottom_right", HotkeyAction::MoveBottomRight),
        ]
        .iter()
        .cloned()
        .collect();

        // Parse each hotkey from config
        for (action_name, key_string) in &hotkey_config {
            if let Some(action) = action_map.get(action_name.as_str()) {
                if let Some(hotkey) = Hotkey::parse(key_string) {
                    info!("Registered hotkey: {} -> {:?}", action_name, action);
                    hotkeys.insert(hotkey, *action);
                } else {
                    warn!("Failed to parse hotkey for {}: {}", action_name, key_string);
                }
            }
        }

        // No fallback defaults - only use hotkeys from config
        // If no hotkeys are configured, the hotkeys hashmap will remain empty
        // and no global hotkeys will be active

        let handle = thread::spawn(move || {
            // Track modifier key states
            let mut ctrl_pressed = false;
            let mut alt_pressed = false;
            let mut shift_pressed = false;
            let mut super_pressed = false;

            // Track which hotkeys have already been triggered (to avoid repeat while holding)
            let mut triggered_keys: HashMap<Key, bool> = HashMap::new();

            info!(
                "Hotkey listener started, watching for {} hotkey combinations",
                hotkeys.len()
            );
        .collect();

        // Parse each hotkey from config
        for (action_name, key_string) in &hotkey_config {
            if let Some(action) = action_map.get(action_name.as_str()) {
                if let Some(hotkey) = Hotkey::parse(key_string) {
                    info!("Registered hotkey: {} -> {:?} (key={:?}, ctrl={}, alt={}, shift={}, super={})", 
                          action_name, action, hotkey.key, hotkey.ctrl, hotkey.alt, hotkey.shift, hotkey.super_key);
                    hotkeys.insert(hotkey, *action);
                } else {
                    warn!("Failed to parse hotkey for {}: {}", action_name, key_string);
                }
            }
        }

        // No fallback defaults - only use hotkeys from config
        // If no hotkeys are configured, the hotkeys hashmap will remain empty
        // and no global hotkeys will be active

        let handle = thread::spawn(move || {
            // Track modifier key states
            let mut ctrl_pressed = false;
            let mut alt_pressed = false;
            let mut shift_pressed = false;
            let mut super_pressed = false;

            // Track which hotkeys have already been triggered (to avoid repeat while holding)
            let mut triggered_keys: HashMap<Key, bool> = HashMap::new();

            info!(
                "Hotkey listener started, watching for {} hotkey combinations",
                hotkeys.len()
            );
            debug!("Registered hotkeys: {:?}", hotkeys);

            if let Err(error) = listen(move |event| {
                if !running_clone.load(Ordering::SeqCst) {
                    debug!("Hotkey listener: running flag is false, exiting");
                    return;
                }

                match event.event_type {
                    EventType::KeyPress(key) => {
                        // Update modifier states
                        match key {
                            Key::ControlLeft | Key::ControlRight => {
                                debug!("Modifier pressed: Ctrl");
                                ctrl_pressed = true;
                                return;
                            }
                            Key::Alt | Key::AltGr => {
                                debug!("Modifier pressed: Alt");
                                alt_pressed = true;
                                return;
                            }
                            Key::ShiftLeft | Key::ShiftRight => {
                                debug!("Modifier pressed: Shift");
                                shift_pressed = true;
                                return;
                            }
                            Key::MetaLeft | Key::MetaRight => {
                                debug!("Modifier pressed: Super/Meta");
                                super_pressed = true;
                                return;
                            }
                            _ => {}
                        }

                        // Check if this key is already being held (avoid repeat triggers)
                        if triggered_keys.contains_key(&key) {
                            debug!("Key {:?} already triggered, ignoring repeat", key);
                            return;
                        }

                        // Build the hotkey with current modifier state
                        let hotkey = Hotkey {
                            key,
                            ctrl: ctrl_pressed,
                            alt: alt_pressed,
                            shift: shift_pressed,
                            super_key: super_pressed,
                        };

                        debug!(
                            "Checking hotkey: {:?} (ctrl={}, alt={}, shift={}, super={})",
                            hotkey.key, ctrl_pressed, alt_pressed, shift_pressed, super_pressed
                        );

                        if let Some(action) = hotkeys.get(&hotkey) {
                            info!("Hotkey triggered: {:?} -> {:?}", hotkey, action);
                            callback(*action);
                            triggered_keys.insert(key, true);
                        } else {
                            debug!("No hotkey registered for: {:?}", hotkey);
                        }
                    }
                    EventType::KeyRelease(key) => {
                        // Update modifier states
                        match key {
                            Key::ControlLeft | Key::ControlRight => {
                                debug!("Modifier released: Ctrl");
                                ctrl_pressed = false;
                            }
                            Key::Alt | Key::AltGr => {
                                debug!("Modifier released: Alt");
                                alt_pressed = false;
                            }
                            Key::ShiftLeft | Key::ShiftRight => {
                                debug!("Modifier released: Shift");
                                shift_pressed = false;
                            }
                            Key::MetaLeft | Key::MetaRight => {
                                debug!("Modifier released: Super/Meta");
                                super_pressed = false;
                            }
                            _ => {
                                // Clear the triggered state when key is released
                                if triggered_keys.remove(&key).is_some() {
                                    debug!("Key released: {:?}", key);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }) {
                error!("Hotkey listener error: {:?}", error);
            }

            info!("Hotkey listener stopped");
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
