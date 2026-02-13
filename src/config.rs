use anyhow::{Context, Result};
use log::info;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum WindowSize {
    Small,
    #[default]
    Medium,
    Large,
    Fullscreen,
    Custom,
}

impl WindowSize {
    pub fn dimensions(&self) -> (u32, u32) {
        match self {
            WindowSize::Small => (640, 480),   // Minimum 480p
            WindowSize::Medium => (1280, 720), // Default 720p
            WindowSize::Large => (1920, 1080), // 1080p
            WindowSize::Fullscreen => (0, 0),  // Special case - use monitor size
            WindowSize::Custom => (1280, 720), // Default custom size 720p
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
    1280
}
fn default_resolution_height() -> u32 {
    720
}

impl Default for CameraSettings {
    fn default() -> Self {
        Self {
            frame_rate: 30,
            resolution_width: 1280,
            resolution_height: 720,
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
    #[serde(default)]
    pub window_x: Option<i32>,
    #[serde(default)]
    pub window_y: Option<i32>,
}

fn default_is_streaming() -> bool {
    true
}
fn default_custom_width() -> u32 {
    1280
}
fn default_custom_height() -> u32 {
    720
}
fn default_window_size() -> WindowSize {
    WindowSize::Medium // 720p by default
}

fn default_hotkeys() -> HashMap<String, String> {
    // No default hotkeys - only use those from config.toml
    HashMap::new()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            always_on_top: false,
            current_camera_index: 0,
            is_streaming: true,
            hotkeys: default_hotkeys(),
            window_size: WindowSize::Medium, // 720p
            start_minimized: false,
            camera: CameraSettings::default(), // 720p 30fps
            custom_window_width: 1280,
            custom_window_height: 720,
            window_x: None,
            window_y: None,
        }
    }
}

pub struct ConfigManager {
    config: Config,
    config_path: PathBuf,
}

impl ConfigManager {
    pub fn new() -> Self {
        // Try multiple config locations in order of priority:
        // 1. Current working directory (for development with `cargo run`)
        // 2. Next to the executable binary (for release/installed builds)
        // 3. User config directory (~/.config/webcam-rs/)
        let local_config_path = PathBuf::from("config.toml");

        // Get the directory where the executable lives
        let exe_config_path = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("config.toml")));

        let (config_path, config) = if local_config_path.exists() {
            info!("Loading config from CWD: {:?}", local_config_path);
            match Self::load_config(&local_config_path) {
                Ok(cfg) => (local_config_path, cfg),
                Err(e) => {
                    log::warn!("Failed to load local config: {}, using defaults", e);
                    (local_config_path, Config::default())
                }
            }
        } else if let Some(ref exe_path) = exe_config_path {
            if exe_path.exists() {
                info!("Loading config from executable dir: {:?}", exe_path);
                match Self::load_config(exe_path) {
                    Ok(cfg) => (exe_path.clone(), cfg),
                    Err(e) => {
                        log::warn!("Failed to load exe-dir config: {}, using defaults", e);
                        (exe_path.clone(), Config::default())
                    }
                }
            } else {
                // Fall back to user config directory
                let config_path = Self::get_config_path();
                info!("Loading config from user dir: {:?}", config_path);
                let config = Self::load_config(&config_path).unwrap_or_else(|e| {
                    log::warn!("Failed to load config: {}, using defaults", e);
                    Config::default()
                });
                (config_path, config)
            }
        } else {
            // Fall back to user config directory
            let config_path = Self::get_config_path();
            info!("Loading config from user dir: {:?}", config_path);
            let config = Self::load_config(&config_path).unwrap_or_else(|e| {
                log::warn!("Failed to load config: {}, using defaults", e);
                Config::default()
            });
            (config_path, config)
        };

        info!("Config loaded from: {:?}", config_path);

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
        log::debug!("Config saved successfully");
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
