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
    // Initialize the logger
    init();

    // Initialize GTK for tray icon support on Linux
    #[cfg(target_os = "linux")]
    gtk::init().expect("Failed to initialize GTK");

    Application::new().unwrap().run();
}
