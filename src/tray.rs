use anyhow::Result;
use tray_icon::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    TrayIconBuilder,
};

use crate::config::WindowSize;

#[allow(dead_code)]
const ID_SHOW: &str = "show";
#[allow(dead_code)]
const ID_HIDE: &str = "hide";
#[allow(dead_code)]
const ID_TOGGLE_CAMERA: &str = "toggle_camera";
#[allow(dead_code)]
const ID_ALWAYS_ON_TOP: &str = "always_on_top";
#[allow(dead_code)]
const ID_BORDERLESS: &str = "borderless";
#[allow(dead_code)]
const ID_QUIT: &str = "quit";
const ID_SIZE_SMALL: &str = "size_small";
const ID_SIZE_MEDIUM: &str = "size_medium";
const ID_SIZE_LARGE: &str = "size_large";
const ID_SIZE_FULLSCREEN: &str = "size_fullscreen";

pub type TrayEventCallback = Box<dyn Fn(TrayEvent) + Send>;

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub enum TrayEvent {
    Show,
    Hide,
    ToggleCamera,
    ToggleAlwaysOnTop,
    ToggleBorderless,
    SelectCamera(usize),
    SetWindowSize(WindowSize),
    Quit,
}

pub struct TrayManager {
    _tray_icon: tray_icon::TrayIcon,
    #[allow(dead_code)]
    event_callback: Option<TrayEventCallback>,
    #[allow(dead_code)]
    camera_names: Vec<String>,
    #[allow(dead_code)]
    current_camera_index: usize,
    #[allow(dead_code)]
    is_streaming: bool,
    #[allow(dead_code)]
    always_on_top: bool,
    #[allow(dead_code)]
    borderless: bool,
}

impl TrayManager {
    pub fn new(
        camera_names: &[String],
        current_camera_index: usize,
        is_streaming: bool,
        always_on_top: bool,
        borderless: bool,
        event_callback: TrayEventCallback,
    ) -> Result<Self> {
        let camera_names = camera_names.to_vec();
        let menu = Self::build_menu(
            &camera_names,
            current_camera_index,
            is_streaming,
            always_on_top,
            borderless,
            WindowSize::Medium,
        )?;

        // Create a simple icon (16x16 RGBA)
        let icon = Self::create_default_icon()?;

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Webcam Viewer")
            .with_icon(icon)
            .build()?;

        Ok(Self {
            _tray_icon: tray_icon,
            event_callback: Some(event_callback),
            camera_names,
            current_camera_index,
            is_streaming,
            always_on_top,
            borderless,
        })
    }

    fn create_default_icon() -> Result<tray_icon::Icon> {
        // Create a simple 16x16 camera icon
        let width = 16u32;
        let height = 16u32;
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);

        // Simple camera icon pattern (white camera shape on transparent background)
        for y in 0..height {
            for x in 0..width {
                // Create a simple camera shape
                let is_camera = Self::is_camera_pixel(x, y);

                if is_camera {
                    // White color with full opacity
                    rgba.push(255); // R
                    rgba.push(255); // G
                    rgba.push(255); // B
                    rgba.push(255); // A
                } else {
                    // Transparent
                    rgba.push(0);
                    rgba.push(0);
                    rgba.push(0);
                    rgba.push(0);
                }
            }
        }

        tray_icon::Icon::from_rgba(rgba, width, height)
            .map_err(|e| anyhow::anyhow!("Failed to create icon: {}", e))
    }

    fn is_camera_pixel(x: u32, y: u32) -> bool {
        // Camera body (rectangle in the middle)
        let in_body = (2..14).contains(&x) && (5..12).contains(&y);

        // Camera lens (circle in the center)
        let dx = (x as i32 - 8).abs();
        let dy = (y as i32 - 8).abs();
        let in_lens = dx <= 2 && dy <= 2 && (dx + dy) <= 3;

        // Flash (small rectangle on top)
        let in_flash = (5..8).contains(&x) && (3..5).contains(&y);

        in_body || in_lens || in_flash
    }

    fn build_menu(
        camera_names: &[String],
        current_camera_index: usize,
        is_streaming: bool,
        always_on_top: bool,
        borderless: bool,
        current_size: WindowSize,
    ) -> Result<Menu> {
        let quit_item = MenuItem::with_id(ID_QUIT, "Quit", true, None);
        let show_item = MenuItem::with_id(ID_SHOW, "Show", true, None);
        let hide_item = MenuItem::with_id(ID_HIDE, "Hide", true, None);
        let toggle_camera_item = MenuItem::with_id(
            ID_TOGGLE_CAMERA,
            if is_streaming {
                "Disable Camera"
            } else {
                "Enable Camera"
            },
            true,
            None,
        );
        let always_on_top_item = MenuItem::with_id(
            ID_ALWAYS_ON_TOP,
            if always_on_top {
                "✓ Always on Top"
            } else {
                "Always on Top"
            },
            true,
            None,
        );
        let borderless_item = MenuItem::with_id(
            ID_BORDERLESS,
            if borderless {
                "✓ Borderless"
            } else {
                "Borderless"
            },
            true,
            None,
        );

        // Camera selection submenu
        let camera_menu = Submenu::new("Select Camera", true);
        for (idx, name) in camera_names.iter().enumerate() {
            let item_id = format!("camera_{}", idx);
            let item = MenuItem::with_id(
                &item_id,
                format!(
                    "{} {}",
                    if idx == current_camera_index {
                        "✓"
                    } else {
                        ""
                    },
                    name
                ),
                true,
                None,
            );
            camera_menu.append(&item)?;
        }

        // Window size submenu
        let size_menu = Submenu::new("Window Size", true);
        let small_item = MenuItem::with_id(
            ID_SIZE_SMALL,
            format!(
                "{} Small (320x240)",
                if current_size == WindowSize::Small {
                    "✓"
                } else {
                    ""
                }
            ),
            true,
            None,
        );
        let medium_item = MenuItem::with_id(
            ID_SIZE_MEDIUM,
            format!(
                "{} Medium (640x480)",
                if current_size == WindowSize::Medium {
                    "✓"
                } else {
                    ""
                }
            ),
            true,
            None,
        );
        let large_item = MenuItem::with_id(
            ID_SIZE_LARGE,
            format!(
                "{} Large (1280x720)",
                if current_size == WindowSize::Large {
                    "✓"
                } else {
                    ""
                }
            ),
            true,
            None,
        );
        let fullscreen_item = MenuItem::with_id(
            ID_SIZE_FULLSCREEN,
            format!(
                "{} Fullscreen",
                if current_size == WindowSize::Fullscreen {
                    "✓"
                } else {
                    ""
                }
            ),
            true,
            None,
        );
        size_menu.append(&small_item)?;
        size_menu.append(&medium_item)?;
        size_menu.append(&large_item)?;
        size_menu.append(&fullscreen_item)?;

        let tray_menu = Menu::new();
        tray_menu.append(&show_item)?;
        tray_menu.append(&hide_item)?;
        tray_menu.append(&toggle_camera_item)?;
        tray_menu.append(&PredefinedMenuItem::separator())?;
        tray_menu.append(&always_on_top_item)?;
        tray_menu.append(&borderless_item)?;
        tray_menu.append(&size_menu)?;
        tray_menu.append(&camera_menu)?;
        tray_menu.append(&PredefinedMenuItem::separator())?;
        tray_menu.append(&quit_item)?;

        Ok(tray_menu)
    }

    #[allow(dead_code)]
    pub fn handle_menu_event(&self, id: &str) -> Option<TrayEvent> {
        match id {
            ID_SHOW => Some(TrayEvent::Show),
            ID_HIDE => Some(TrayEvent::Hide),
            ID_TOGGLE_CAMERA => Some(TrayEvent::ToggleCamera),
            ID_ALWAYS_ON_TOP => Some(TrayEvent::ToggleAlwaysOnTop),
            ID_BORDERLESS => Some(TrayEvent::ToggleBorderless),
            ID_SIZE_SMALL => Some(TrayEvent::SetWindowSize(WindowSize::Small)),
            ID_SIZE_MEDIUM => Some(TrayEvent::SetWindowSize(WindowSize::Medium)),
            ID_SIZE_LARGE => Some(TrayEvent::SetWindowSize(WindowSize::Large)),
            ID_SIZE_FULLSCREEN => Some(TrayEvent::SetWindowSize(WindowSize::Fullscreen)),
            ID_QUIT => Some(TrayEvent::Quit),
            _ => {
                if id.starts_with("camera_") {
                    if let Ok(index) = id.trim_start_matches("camera_").parse::<usize>() {
                        if index < self.camera_names.len() {
                            return Some(TrayEvent::SelectCamera(index));
                        }
                    }
                }
                None
            }
        }
    }

    #[allow(dead_code)]
    pub fn trigger_callback(&self, event: TrayEvent) {
        if let Some(callback) = &self.event_callback {
            callback(event);
        }
    }
}
