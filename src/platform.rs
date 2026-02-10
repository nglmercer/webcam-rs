use winit::window::Window;

#[cfg(target_os = "windows")]
pub mod windows {
    use super::Window;
    use winit::platform::windows::WindowExtWindows;

    pub fn set_always_on_top(window: &Window, enabled: bool) {
        window.set_always_on_top(enabled);
    }
}

#[cfg(target_os = "linux")]
pub mod linux {
    use super::Window;
    
    pub fn set_always_on_top(_window: &Window, _enabled: bool) {
        // Linux always-on-top would need additional tooling
        // For now, we leave this as a placeholder
    }
}

#[cfg(target_os = "macos")]
pub mod macos {
    use super::Window;
    
    pub fn set_always_on_top(_window: &Window, _enabled: bool) {
        // macOS implementation would go here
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