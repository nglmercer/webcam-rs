use std::collections::HashMap;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct Config {
    pub always_on_top: bool,
    pub current_camera_index: usize,
    pub is_streaming: bool,
    pub hotkeys: HashMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        let mut hotkeys = HashMap::new();
        hotkeys.insert("toggle_camera".to_string(), "F9".to_string());
        
        Self {
            always_on_top: false,
            current_camera_index: 0,
            is_streaming: false,
            hotkeys,
        }
    }
}

pub struct ConfigManager {
    #[allow(dead_code)]
    config: Config,
}

impl ConfigManager {
    pub fn new() -> Self {
        Self {
            config: Config::default(),
        }
    }

    #[allow(dead_code)]
    pub fn get(&self, key: &str) -> Option<&bool> {
        match key {
            "always_on_top" => Some(&self.config.always_on_top),
            "is_streaming" => Some(&self.config.is_streaming),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn set(&mut self, key: &str, value: bool) {
        match key {
            "always_on_top" => self.config.always_on_top = value,
            "is_streaming" => self.config.is_streaming = value,
            _ => {}
        }
    }

    #[allow(dead_code)]
    pub fn current_camera_index(&self) -> usize {
        self.config.current_camera_index
    }

    #[allow(dead_code)]
    pub fn set_camera_index(&mut self, index: usize) {
        self.config.current_camera_index = index;
    }

    #[allow(dead_code)]
    pub fn hotkey_for_action(&self, action: &str) -> Option<&String> {
        self.config.hotkeys.get(action)
    }

    #[allow(dead_code)]
    pub fn config(&self) -> &Config {
        &self.config
    }
}