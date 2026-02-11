use winit::window::{Window, WindowLevel};

#[cfg(target_os = "windows")]
pub mod windows {
    use super::Window;
    use super::WindowLevel;

    pub fn set_always_on_top(window: &Window, enabled: bool) {
        let level = if enabled {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        window.set_window_level(level);
    }
}

#[cfg(target_os = "linux")]
pub mod linux {
    use super::Window;
    use super::WindowLevel;

    pub fn set_always_on_top(window: &Window, enabled: bool) {
        let level = if enabled {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        window.set_window_level(level);
    }
}

#[cfg(target_os = "macos")]
pub mod macos {
    use super::Window;
    use super::WindowLevel;

    pub fn set_always_on_top(window: &Window, enabled: bool) {
        let level = if enabled {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        window.set_window_level(level);
    }
}

pub fn set_always_on_top(window: &Window, enabled: bool) {
    #[cfg(target_os = "windows")]
    windows::set_always_on_top(window, enabled);

    #[cfg(target_os = "linux")]
    linux::set_always_on_top(window, enabled);

    #[cfg(target_os = "macos")]
    macos::set_always_on_top(window, enabled);
}
