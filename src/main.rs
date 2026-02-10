mod camera;
mod config;
mod hotkeys;
mod platform;
mod tray;
mod ui;

use ui::Application;

fn main() {
    Application::new().unwrap().run();
}
