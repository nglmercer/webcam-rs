use anyhow::Result;
use tray_icon::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    TrayIconBuilder,
};

#[allow(dead_code)]
const ID_SHOW: &str = "show";
#[allow(dead_code)]
const ID_HIDE: &str = "hide";
#[allow(dead_code)]
const ID_TOGGLE_CAMERA: &str = "toggle_camera";
#[allow(dead_code)]
const ID_ALWAYS_ON_TOP: &str = "always_on_top";
#[allow(dead_code)]
const ID_QUIT: &str = "quit";

pub type TrayEventCallback = Box<dyn Fn(TrayEvent) + Send>;

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub enum TrayEvent {
    Show,
    Hide,
    ToggleCamera,
    ToggleAlwaysOnTop,
    SelectCamera(usize),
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
}

impl TrayManager {
    pub fn new(
        camera_names: &[String],
        current_camera_index: usize,
        is_streaming: bool,
        always_on_top: bool,
        event_callback: TrayEventCallback,
    ) -> Result<Self> {
        let camera_names = camera_names.to_vec();
        let menu = Self::build_menu(
            &camera_names,
            current_camera_index,
            is_streaming,
            always_on_top,
        )?;

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Webcam Viewer")
            .build()?;

        Ok(Self {
            _tray_icon: tray_icon,
            event_callback: Some(event_callback),
            camera_names,
            current_camera_index,
            is_streaming,
            always_on_top,
        })
    }

    fn build_menu(
        camera_names: &[String],
        current_camera_index: usize,
        is_streaming: bool,
        always_on_top: bool,
    ) -> Result<Menu> {
        let quit_item = MenuItem::with_id(ID_QUIT, "Quit", true, None);
        let show_item = MenuItem::with_id(ID_SHOW, "Show", true, None);
        let hide_item = MenuItem::with_id(ID_HIDE, "Hide", true, None);
        let toggle_camera_item = MenuItem::with_id(
            ID_TOGGLE_CAMERA,
            if is_streaming { "Disable Camera" } else { "Enable Camera" },
            true,
            None,
        );
        let always_on_top_item = MenuItem::with_id(
            ID_ALWAYS_ON_TOP,
            if always_on_top { "✓ Always on Top" } else { "Always on Top" },
            true,
            None,
        );

        let camera_menu = Submenu::new("Select Camera", true);
        for (idx, name) in camera_names.iter().enumerate() {
            let item_id = format!("camera_{}", idx);
            let item = MenuItem::with_id(
                &item_id,
                &format!("{} {}", if idx == current_camera_index { "✓" } else { "" }, name),
                true,
                None,
            );
            camera_menu.append(&item)?;
        }

        let tray_menu = Menu::new();
        tray_menu.append(&show_item)?;
        tray_menu.append(&hide_item)?;
        tray_menu.append(&toggle_camera_item)?;
        tray_menu.append(&PredefinedMenuItem::separator())?;
        tray_menu.append(&always_on_top_item)?;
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
