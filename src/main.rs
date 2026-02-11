mod camera;
mod config;
mod hotkeys;
mod logger;
mod platform;
mod tray;
mod ui;

use logger::init;

use ui::Application;

fn main() {
    // Force X11 backend on Linux instead of Wayland for both GTK and winit
    #[cfg(target_os = "linux")]
    {
        use std::env;
        // Force GTK to use X11
        env::set_var("GDK_BACKEND", "x11");
        env::set_var("CLUTTER_BACKEND", "x11");
        // Force winit to use X11 backend
        env::set_var("WINIT_UNIX_BACKEND", "x11");
    }

    // Initialize the logger
    init();

    // Initialize GTK for tray icon support on Linux
    #[cfg(target_os = "linux")]
    gtk::init().expect("Failed to initialize GTK");

    Application::new().unwrap().run();
}
