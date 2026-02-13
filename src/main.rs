mod camera;
mod config;
mod hotkeys;
mod logger;
mod tray;
mod ui;

use logger::init;
use ui::Application;

fn main() {
    // =========================================================================
    // CRITICAL: Set environment variables BEFORE any library code runs.
    // These MUST be set before GTK, winit, wgpu, or any X11/Wayland library
    // is loaded or initialized.
    //
    // env::set_var is used here in the very beginning of main(), before any
    // threads are spawned or libraries initialized, which is safe.
    // =========================================================================
    #[cfg(target_os = "linux")]
    let original_wayland_display = {
        use std::env;

        // Force X11 backend for GTK/Clutter AND minifb
        // minifb 0.27 auto-selects Wayland backend if WAYLAND_DISPLAY is set,
        // which breaks X11-based window positioning and always-on-top.
        // By removing WAYLAND_DISPLAY, minifb falls back to X11 (via XWayland).
        let original = env::var("WAYLAND_DISPLAY").ok();
        env::remove_var("WAYLAND_DISPLAY");

        env::set_var("GDK_BACKEND", "x11");
        env::set_var("CLUTTER_BACKEND", "x11");

        // CRITICAL: Initialize X11 thread support BEFORE any X11 operations.
        // This is required because multiple threads access X11:
        //   - Main thread: GTK + windowing
        //   - Hotkey thread: rdev::listen (uses X11 for global key capture)
        //
        // Without XInitThreads(), the app can crash randomly with:
        //   - SIGQUIT / SIGABRT
        //   - "Xlib: unexpected async reply"
        //   - Deadlocks in X11 protocol handling
        //
        // This MUST be called before ANY X11 function, including XOpenDisplay.
        // See: https://www.x.org/releases/current/doc/man/man3/XInitThreads.3.xhtml
        unsafe {
            let result = x11::xlib::XInitThreads();
            if result == 0 {
                eprintln!("WARNING: XInitThreads() failed - X11 threading may be unreliable");
            }
        }

        original
    };

    // Initialize the logger (after env vars are set so RUST_LOG can be overridden)
    init();

    // Log the display server configuration for debugging
    #[cfg(target_os = "linux")]
    {
        use std::env;
        log::info!(
            "Display config: XDG_SESSION_TYPE={}, WAYLAND_DISPLAY={} (removed to force X11), DISPLAY={}, GDK_BACKEND={}",
            env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unset".into()),
            original_wayland_display.as_deref().unwrap_or("unset"),
            env::var("DISPLAY").unwrap_or_else(|_| "unset".into()),
            env::var("GDK_BACKEND").unwrap_or_else(|_| "unset".into()),
        );
    }

    // Initialize GTK for tray icon support on Linux
    // This MUST happen after env vars and XInitThreads() but BEFORE the event loop
    #[cfg(target_os = "linux")]
    {
        if let Err(e) = gtk::init() {
            log::error!("Failed to initialize GTK: {}. Tray icon may not work.", e);
            // Don't panic - continue without tray support if possible
        }
    }

    match Application::new() {
        Ok(app) => app.run(),
        Err(e) => {
            log::error!("Failed to create application: {:?}", e);
            eprintln!("Fatal: Failed to create application: {:?}", e);
            std::process::exit(1);
        }
    }
}
