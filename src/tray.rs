use anyhow::Result;
use std::cell::RefCell;
use std::rc::Rc;
use tray_icon::{
    menu::{
        CheckMenuItem, CheckMenuItemBuilder, Menu, MenuId, MenuItemBuilder, PredefinedMenuItem,
        Submenu,
    },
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

/// State struct to hold checkable menu items for dynamic updates
pub struct TrayState {
    pub always_on_top_item: CheckMenuItem,
    pub borderless_item: CheckMenuItem,
    pub camera_items: Vec<CheckMenuItem>,
    pub size_small_item: CheckMenuItem,
    pub size_medium_item: CheckMenuItem,
    pub size_large_item: CheckMenuItem,
    pub size_fullscreen_item: CheckMenuItem,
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
    /// Shared state for menu items that can be checked/unchecked
    /// Using Rc<RefCell<>> since CheckMenuItem is not Send + Sync
    #[allow(dead_code)]
    state: Rc<RefCell<TrayState>>,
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

        // Create checkable menu items with initial states
        let state = Self::create_menu_state(
            current_camera_index,
            always_on_top,
            borderless,
            WindowSize::Medium,
            camera_names.len(),
        )?;

        let menu = Self::build_menu_with_state(&camera_names, &state)?;
        let icon = Self::create_default_icon()?;

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Webcam Viewer")
            .with_icon(icon)
            .build()?;

        let state = Rc::new(RefCell::new(state));

        Ok(Self {
            _tray_icon: tray_icon,
            event_callback: Some(event_callback),
            camera_names,
            current_camera_index,
            is_streaming,
            always_on_top,
            borderless,
            state,
        })
    }

    /// Create the menu state with all checkable items
    fn create_menu_state(
        current_camera_index: usize,
        always_on_top: bool,
        borderless: bool,
        current_size: WindowSize,
        camera_count: usize,
    ) -> Result<TrayState> {
        // Create checkable items for boolean toggles using builder pattern
        let always_on_top_item = CheckMenuItemBuilder::new()
            .id(MenuId::new(ID_ALWAYS_ON_TOP))
            .text("Always on Top")
            .enabled(true)
            .checked(always_on_top)
            .build();

        let borderless_item = CheckMenuItemBuilder::new()
            .id(MenuId::new(ID_BORDERLESS))
            .text("Borderless")
            .enabled(true)
            .checked(borderless)
            .build();

        // Create checkable items for camera selection
        let camera_items: Vec<CheckMenuItem> = (0..camera_count)
            .map(|idx| {
                let item_id = format!("camera_{}", idx);
                CheckMenuItemBuilder::new()
                    .id(MenuId::new(&item_id))
                    .text(format!("Camera {}", idx + 1))
                    .enabled(true)
                    .checked(idx == current_camera_index)
                    .build()
            })
            .collect();

        // Create checkable items for window sizes
        let size_small_item = CheckMenuItemBuilder::new()
            .id(MenuId::new(ID_SIZE_SMALL))
            .text("Small (320x240)")
            .enabled(true)
            .checked(current_size == WindowSize::Small)
            .build();

        let size_medium_item = CheckMenuItemBuilder::new()
            .id(MenuId::new(ID_SIZE_MEDIUM))
            .text("Medium (640x480)")
            .enabled(true)
            .checked(current_size == WindowSize::Medium)
            .build();

        let size_large_item = CheckMenuItemBuilder::new()
            .id(MenuId::new(ID_SIZE_LARGE))
            .text("Large (1280x720)")
            .enabled(true)
            .checked(current_size == WindowSize::Large)
            .build();

        let size_fullscreen_item = CheckMenuItemBuilder::new()
            .id(MenuId::new(ID_SIZE_FULLSCREEN))
            .text("Fullscreen")
            .enabled(true)
            .checked(current_size == WindowSize::Fullscreen)
            .build();

        Ok(TrayState {
            always_on_top_item,
            borderless_item,
            camera_items,
            size_small_item,
            size_medium_item,
            size_large_item,
            size_fullscreen_item,
        })
    }

    /// Build menu using the state's checkable items
    fn build_menu_with_state(_camera_names: &[String], state: &TrayState) -> Result<Menu> {
        // Use builder pattern for MenuItem as well
        let quit_item = MenuItemBuilder::new()
            .id(MenuId::new(ID_QUIT))
            .text("Quit")
            .enabled(true)
            .build();

        let show_item = MenuItemBuilder::new()
            .id(MenuId::new(ID_SHOW))
            .text("Show")
            .enabled(true)
            .build();

        let hide_item = MenuItemBuilder::new()
            .id(MenuId::new(ID_HIDE))
            .text("Hide")
            .enabled(true)
            .build();

        let toggle_camera_item = MenuItemBuilder::new()
            .id(MenuId::new(ID_TOGGLE_CAMERA))
            .text("Toggle Camera")
            .enabled(true)
            .build();

        // Camera selection submenu with checkable items
        let camera_menu = Submenu::new("Select Camera", true);
        for item in &state.camera_items {
            camera_menu.append(item)?;
        }

        // Window size submenu with checkable items
        let size_menu = Submenu::new("Window Size", true);
        size_menu.append(&state.size_small_item)?;
        size_menu.append(&state.size_medium_item)?;
        size_menu.append(&state.size_large_item)?;
        size_menu.append(&state.size_fullscreen_item)?;

        // Build main menu
        let tray_menu = Menu::new();
        tray_menu.append(&show_item)?;
        tray_menu.append(&hide_item)?;
        tray_menu.append(&toggle_camera_item)?;
        tray_menu.append(&PredefinedMenuItem::separator())?;
        tray_menu.append(&state.always_on_top_item)?; // CheckMenuItem
        tray_menu.append(&state.borderless_item)?; // CheckMenuItem
        tray_menu.append(&size_menu)?;
        tray_menu.append(&camera_menu)?;
        tray_menu.append(&PredefinedMenuItem::separator())?;
        tray_menu.append(&quit_item)?;

        Ok(tray_menu)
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

    /// Update the always on top state
    #[allow(dead_code)]
    pub fn set_always_on_top(&self, value: bool) {
        if let Ok(state) = self.state.try_borrow() {
            state.always_on_top_item.set_checked(value);
        }
    }

    /// Update the borderless state
    #[allow(dead_code)]
    pub fn set_borderless(&self, value: bool) {
        if let Ok(state) = self.state.try_borrow() {
            state.borderless_item.set_checked(value);
        }
    }

    /// Update the selected camera (radio-style: check selected, uncheck others)
    #[allow(dead_code)]
    pub fn set_selected_camera(&self, index: usize) {
        if let Ok(state) = self.state.try_borrow() {
            for (i, item) in state.camera_items.iter().enumerate() {
                item.set_checked(i == index);
            }
        }
    }

    /// Update the window size selection (radio-style: check selected, uncheck others)
    #[allow(dead_code)]
    pub fn set_window_size(&self, size: WindowSize) {
        if let Ok(state) = self.state.try_borrow() {
            state.size_small_item.set_checked(size == WindowSize::Small);
            state
                .size_medium_item
                .set_checked(size == WindowSize::Medium);
            state.size_large_item.set_checked(size == WindowSize::Large);
            state
                .size_fullscreen_item
                .set_checked(size == WindowSize::Fullscreen);
        }
    }

    #[allow(dead_code)]
    pub fn handle_menu_event(&self, id: &str) -> Option<TrayEvent> {
        match id {
            ID_SHOW => Some(TrayEvent::Show),
            ID_HIDE => Some(TrayEvent::Hide),
            ID_TOGGLE_CAMERA => Some(TrayEvent::ToggleCamera),
            ID_ALWAYS_ON_TOP => {
                // Toggle the checkbox state
                if let Ok(state) = self.state.try_borrow() {
                    let current = state.always_on_top_item.is_checked();
                    state.always_on_top_item.set_checked(!current);
                }
                Some(TrayEvent::ToggleAlwaysOnTop)
            }
            ID_BORDERLESS => {
                // Toggle the checkbox state
                if let Ok(state) = self.state.try_borrow() {
                    let current = state.borderless_item.is_checked();
                    state.borderless_item.set_checked(!current);
                }
                Some(TrayEvent::ToggleBorderless)
            }
            ID_SIZE_SMALL => {
                // Radio-like behavior: uncheck others, check this one
                if let Ok(state) = self.state.try_borrow() {
                    state.size_small_item.set_checked(true);
                    state.size_medium_item.set_checked(false);
                    state.size_large_item.set_checked(false);
                    state.size_fullscreen_item.set_checked(false);
                }
                Some(TrayEvent::SetWindowSize(WindowSize::Small))
            }
            ID_SIZE_MEDIUM => {
                // Radio-like behavior: uncheck others, check this one
                if let Ok(state) = self.state.try_borrow() {
                    state.size_small_item.set_checked(false);
                    state.size_medium_item.set_checked(true);
                    state.size_large_item.set_checked(false);
                    state.size_fullscreen_item.set_checked(false);
                }
                Some(TrayEvent::SetWindowSize(WindowSize::Medium))
            }
            ID_SIZE_LARGE => {
                // Radio-like behavior: uncheck others, check this one
                if let Ok(state) = self.state.try_borrow() {
                    state.size_small_item.set_checked(false);
                    state.size_medium_item.set_checked(false);
                    state.size_large_item.set_checked(true);
                    state.size_fullscreen_item.set_checked(false);
                }
                Some(TrayEvent::SetWindowSize(WindowSize::Large))
            }
            ID_SIZE_FULLSCREEN => {
                // Radio-like behavior: uncheck others, check this one
                if let Ok(state) = self.state.try_borrow() {
                    state.size_small_item.set_checked(false);
                    state.size_medium_item.set_checked(false);
                    state.size_large_item.set_checked(false);
                    state.size_fullscreen_item.set_checked(true);
                }
                Some(TrayEvent::SetWindowSize(WindowSize::Fullscreen))
            }
            ID_QUIT => Some(TrayEvent::Quit),
            _ => {
                if id.starts_with("camera_") {
                    if let Ok(index) = id.trim_start_matches("camera_").parse::<usize>() {
                        if index < self.camera_names.len() {
                            // Radio-like behavior: uncheck all cameras, check selected one
                            if let Ok(state) = self.state.try_borrow() {
                                for (i, item) in state.camera_items.iter().enumerate() {
                                    item.set_checked(i == index);
                                }
                            }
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
