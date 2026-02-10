mod camera;
mod config;
mod hotkeys;
mod platform;
mod tray;
mod ui;

use ui::Application;

fn main() {
    // Initialize GTK for tray icon support
    gtk::init().expect("Failed to initialize GTK");
    
    Application::new().unwrap().run();
}
