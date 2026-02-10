mod camera;
mod config;
mod hotkeys;
mod platform;
mod tray;
mod ui;

use anyhow::Result;
use ui::Application;

fn main() -> Result<()> {
    Application::new()?.run()
}