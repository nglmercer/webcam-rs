use anyhow::Result;
use log::{debug, info, warn};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Instant;

use crate::camera::CameraManager;
use crate::config::{ConfigManager, WindowSize};
use crate::hotkeys::{HotkeyAction, HotkeyManager};
use crate::tray::{TrayEvent, TrayManager};
use crate::ui::events::AppEvent;

pub struct State {
    pub camera: CameraManager,
    pub config: ConfigManager,
    pub tray: Option<TrayManager>,
    pub _hotkeys: Option<HotkeyManager>,
    pub always_on_top: Arc<AtomicBool>,
    pub borderless: Arc<AtomicBool>,
    pub quit_requested: Arc<AtomicBool>,
    pub available_cameras: Vec<String>,
    pub current_window_size: WindowSize,
    pub actual_window_size: (usize, usize),
    pub last_frame: Option<image::RgbImage>,
    pub buffer: Vec<u32>,
    pub last_frame_time: Instant,
}

impl State {
    pub fn new(event_sender: crossbeam_channel::Sender<AppEvent>) -> Result<Self> {
        info!("Initializing application state...");

        debug!("Loading configuration...");
        let config_manager = ConfigManager::new();
        let config = config_manager.config();

        debug!("Creating camera...");
        let mut camera = CameraManager::with_settings(
            config.camera.frame_rate,
            (
                config.camera.resolution_width,
                config.camera.resolution_height,
            ),
        )?;

        let available_cameras = camera
            .available_cameras()
            .iter()
            .map(|c| c.name.clone())
            .collect::<Vec<_>>();

        let always_on_top = Arc::new(AtomicBool::new(config.always_on_top));
        let borderless = Arc::new(AtomicBool::new(false)); // Default to false, can be toggled
        let quit_requested = Arc::new(AtomicBool::new(false));

        let current_window_size = config.window_size;
        let (window_width, window_height) = match current_window_size {
            WindowSize::Custom => {
                let w = config.custom_window_width as usize;
                let h = config.custom_window_height as usize;
                info!("Using Custom window size: {}x{}", w, h);
                (w, h)
            }
            WindowSize::Fullscreen => {
                info!("Using Fullscreen window size");
                (640, 480) // Will be overridden or ignored in favor of whatever OS gives
            }
            _ => {
               let (w, h) = current_window_size.dimensions();
               info!("Using {:?} window size: {}x{}", current_window_size, w, h);
               (w as usize, h as usize)
            }
        };

        // Tray Setup
        let sender_clone = event_sender.clone();
        let always_on_top_clone = always_on_top.clone();
        let borderless_clone = borderless.clone();
        let current_index = camera.current_camera_index();
        let is_streaming = camera.is_streaming();

        let event_callback = Box::new(move |tray_event: TrayEvent| {
            // Use current atomic values instead of captured values
            let current_always_on_top = always_on_top_clone.load(Ordering::SeqCst);
            let current_borderless = borderless_clone.load(Ordering::SeqCst);
            
            let event = match tray_event {
                TrayEvent::Show => AppEvent::ShowWindow,
                TrayEvent::Hide => AppEvent::HideWindow,
                TrayEvent::ToggleCamera => AppEvent::ToggleCamera,
                TrayEvent::ToggleAlwaysOnTop => AppEvent::SetAlwaysOnTop(!current_always_on_top),
                TrayEvent::ToggleBorderless => AppEvent::SetBorderless(!current_borderless),
                TrayEvent::SelectCamera(index) => AppEvent::SelectCamera(index),
                TrayEvent::SetWindowSize(size) => AppEvent::SetWindowSize(size),
                TrayEvent::Quit => AppEvent::Quit,
            };
            let _ = sender_clone.send(event);
        });

        let always_on_top_value = always_on_top.load(Ordering::SeqCst);
        let borderless_value = borderless.load(Ordering::SeqCst);

        let tray = TrayManager::new(
            &available_cameras,
            current_index,
            is_streaming,
            always_on_top_value,
            borderless_value,
            event_callback,
        )?;

        // Hotkeys Setup
        let sender_clone = event_sender.clone();
        let hotkey_config = config.hotkeys.clone();
        let hotkeys = HotkeyManager::new(
            move |action| {
                let event = match action {
                    HotkeyAction::ToggleCamera => AppEvent::ToggleCamera,
                    HotkeyAction::MoveTop => AppEvent::MoveWindowTop,
                    HotkeyAction::MoveBottom => AppEvent::MoveWindowBottom,
                    HotkeyAction::MoveLeft => AppEvent::MoveWindowLeft,
                    HotkeyAction::MoveRight => AppEvent::MoveWindowRight,
                    HotkeyAction::MoveTopLeft => AppEvent::MoveWindowTopLeft,
                    HotkeyAction::MoveTopRight => AppEvent::MoveWindowTopRight,
                    HotkeyAction::MoveBottomLeft => AppEvent::MoveWindowBottomLeft,
                    HotkeyAction::MoveBottomRight => AppEvent::MoveWindowBottomRight,
                };
                let _ = sender_clone.send(event);
            },
            hotkey_config,
        )?;

        if let Err(e) = camera.start(0) {
            warn!("Failed to start camera: {:?}", e);
        }

        Ok(Self {
            camera,
            config: config_manager,
            tray: Some(tray),
            _hotkeys: Some(hotkeys),
            always_on_top,
            borderless,
            quit_requested,
            available_cameras,
            current_window_size,
            actual_window_size: (window_width, window_height),
            last_frame: None,
            buffer: vec![0; window_width * window_height],
            last_frame_time: Instant::now(),
        })
    }
}
