use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum WindowSize {
    Small,
    Medium,
    Large,
    Fullscreen,
    Custom,
}

impl Default for WindowSize {
    fn default() -> Self {
        Self::Medium
    }
}

impl WindowSize {
    pub fn dimensions(&self) -> (u32, u32) {
        match self {
            WindowSize::Small => (320, 240),
            WindowSize::Medium => (640, 480),
            WindowSize::Large => (1280, 720),
            WindowSize::Fullscreen => (0, 0), // Special case - use monitor size
            WindowSize::Custom => (640, 480), // Default custom size
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraSettings {
    #[serde(default = "default_frame_rate")]
    pub frame_rate: u32,
    #[serde(default = "default_resolution_width")]
    pub resolution_width: u32,
    #[serde(default = "default_resolution_height")]
    pub resolution_height: u32,
    #[serde(default)]
    pub buffer_size: usize,
}

fn default_frame_rate() -> u32 {
    30
}
fn default_resolution_width() -> u32 {
    640
}
fn default_resolution_height() -> u32 {
    480
}

impl Default for CameraSettings {
    fn default() -> Self {
        Self {
            frame_rate: 30,
            resolution_width: 640,
            resolution_height: 480,
            buffer_size: 2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub always_on_top: bool,
    #[serde(default)]
    pub current_camera_index: usize,
    #[serde(default = "default_is_streaming")]
    pub is_streaming: bool,
    #[serde(default = "default_hotkeys")]
    pub hotkeys: HashMap<String, String>,
    #[serde(default = "default_window_size")]
    pub window_size: WindowSize,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default)]
    pub camera: CameraSettings,
    #[serde(default = "default_custom_width")]
    pub custom_window_width: u32,
    #[serde(default = "default_custom_height")]
    pub custom_window_height: u32,
}

fn default_is_streaming() -> bool {
    true
}
fn default_custom_width() -> u32 {
    800
}
fn default_custom_height() -> u32 {
    600
}
fn default_window_size() -> WindowSize {
    WindowSize::Medium
}

fn default_hotkeys() -> HashMap<String, String> {
    let mut hotkeys = HashMap::new();
    hotkeys.insert("toggle_camera".to_string(), "F9".to_string());
    hotkeys.insert("move_top".to_string(), "Super+Up".to_string());
    hotkeys.insert("move_bottom".to_string(), "Super+Down".to_string());
    hotkeys.insert("move_left".to_string(), "Super+Left".to_string());
    hotkeys.insert("move_right".to_string(), "Super+Right".to_string());
    hotkeys.insert("move_top_left".to_string(), "Super+Home".to_string());
    hotkeys.insert("move_top_right".to_string(), "Super+End".to_string());
    hotkeys.insert("move_bottom_left".to_string(), "Super+PageUp".to_string());
    hotkeys.insert(
        "move_bottom_right".to_string(),
        "Super+PageDown".to_string(),
    );
    hotkeys
}

impl Default for Config {
    fn default() -> Self {
        Self {
            always_on_top: false,
            current_camera_index: 0,
            is_streaming: true,
            hotkeys: default_hotkeys(),
            window_size: WindowSize::Medium,
            start_minimized: false,
            camera: CameraSettings::default(),
            custom_window_width: 800,
            custom_window_height: 600,
        }
    }
}

pub struct ConfigManager {
    config: Config,
    config_path: PathBuf,
}

impl ConfigManager {
    pub fn new() -> Self {
        // Try loading from current directory first (for development)
        let local_config_path = PathBuf::from("config.toml");
        let (config_path, config) = if local_config_path.exists() {
            println!("Loading config from: {:?}", local_config_path);
            match Self::load_config(&local_config_path) {
                Ok(cfg) => (local_config_path, cfg),
                Err(e) => {
                    eprintln!(
                        "Warning: Failed to load local config: {}, using defaults",
                        e
                    );
                    (local_config_path, Config::default())
                }
            }
        } else {
            // Fall back to user config directory
            let config_path = Self::get_config_path();
            println!("Loading config from: {:?}", config_path);
            let config = Self::load_config(&config_path).unwrap_or_else(|e| {
                eprintln!("Warning: Failed to load config: {}, using defaults", e);
                Config::default()
            });
            (config_path, config)
        };

        Self {
            config,
            config_path,
        }
    }

    fn get_config_path() -> PathBuf {
        let config_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("webcam-rs");

        // Create config directory if it doesn't exist
        if !config_dir.exists() {
            fs::create_dir_all(&config_dir).ok();
        }

        config_dir.join("config.toml")
    }

    fn load_config(path: &PathBuf) -> Result<Config> {
        if !path.exists() {
            // Create default config file
            let default_config = Config::default();
            let toml_content = toml::to_string_pretty(&default_config)
                .context("Failed to serialize default config")?;
            fs::write(path, &toml_content).context("Failed to write default config file")?;
            return Ok(default_config);
        }

        let content = fs::read_to_string(path).context("Failed to read config file")?;

        toml::from_str(&content).context("Failed to parse config file")
    }

    pub fn save(&self) -> Result<()> {
        let toml_content =
            toml::to_string_pretty(&self.config).context("Failed to serialize config")?;
        fs::write(&self.config_path, &toml_content).context("Failed to write config file")?;
        Ok(())
    }

    #[allow(dead_code)]
    pub fn get(&self, key: &str) -> Option<&bool> {
        match key {
            "always_on_top" => Some(&self.config.always_on_top),
            "is_streaming" => Some(&self.config.is_streaming),
            "start_minimized" => Some(&self.config.start_minimized),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn set(&mut self, key: &str, value: bool) {
        match key {
            "always_on_top" => self.config.always_on_top = value,
            "is_streaming" => self.config.is_streaming = value,
            "start_minimized" => self.config.start_minimized = value,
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

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn config_mut(&mut self) -> &mut Config {
        &mut self.config
    }
}
