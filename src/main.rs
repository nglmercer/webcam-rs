mod camera;
mod config;
mod hotkeys;
mod platform;
mod tray;
mod ui;

use ui::Application;

fn main() {
    // Initialize GTK for tray icon support on Linux
    #[cfg(target_os = "linux")]
    {
        gtk::init().expect("Failed to initialize GTK");
        // Start a background thread to process GTK events
        std::thread::spawn(move || {
            loop {
                gtk::main_iteration_do(false);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        });
    }
    
    Application::new().unwrap().run();
}
