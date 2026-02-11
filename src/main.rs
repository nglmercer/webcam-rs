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
    // =========================================================================
    // CRITICAL: Set environment variables BEFORE any library code runs.
    // These MUST be set before GTK, winit, wgpu, or any X11/Wayland library
    // is loaded or initialized.
    //
    // env::set_var is used here in the very beginning of main(), before any
    // threads are spawned or libraries initialized, which is safe.
    // =========================================================================
    #[cfg(target_os = "linux")]
    {
        use std::env;

        // Force X11 backend for all components (GTK, winit, GDK, Clutter)
        // This ensures consistent behavior between dev and release builds
        // on Wayland-based systems (apps run via XWayland)
        env::set_var("GDK_BACKEND", "x11");
        env::set_var("CLUTTER_BACKEND", "x11");
        env::set_var("WINIT_UNIX_BACKEND", "x11");

        // Force wgpu to prefer OpenGL over Vulkan for better XWayland compatibility
        // Vulkan on XWayland can have issues with surface creation in release builds
        if env::var("WGPU_BACKEND").is_err() {
            env::set_var("WGPU_BACKEND", "gl");
        }

        // Disable Vulkan validation layers in release to avoid overhead
        if !cfg!(debug_assertions) && env::var("VK_INSTANCE_LAYERS").is_err() {
            env::set_var("VK_INSTANCE_LAYERS", "");
        }

        // CRITICAL: Initialize X11 thread support BEFORE any X11 operations.
        // This is required because multiple threads access X11:
        //   - Main thread: winit event loop + GTK
        //   - Hotkey thread: rdev::listen (uses X11 for global key capture)
        //   - wgpu/pixels: may use X11 for GPU surface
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
    }

    // Initialize the logger (after env vars are set so RUST_LOG can be overridden)
    init();

    // Log the display server configuration for debugging
    #[cfg(target_os = "linux")]
    {
        use std::env;
        log::info!(
            "Display config: XDG_SESSION_TYPE={}, WAYLAND_DISPLAY={}, DISPLAY={}, GDK_BACKEND={}, WINIT_UNIX_BACKEND={}, WGPU_BACKEND={}",
            env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unset".into()),
            env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "unset".into()),
            env::var("DISPLAY").unwrap_or_else(|_| "unset".into()),
            env::var("GDK_BACKEND").unwrap_or_else(|_| "unset".into()),
            env::var("WINIT_UNIX_BACKEND").unwrap_or_else(|_| "unset".into()),
            env::var("WGPU_BACKEND").unwrap_or_else(|_| "unset".into()),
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
