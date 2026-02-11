use anyhow::Result;
use log::{debug, error, info, warn};
use pixels::{Pixels, SurfaceTexture};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Instant;
use winit::{
    dpi::{LogicalSize, PhysicalPosition},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopBuilder},
    window::{Window, WindowBuilder},
};

use crate::camera::CameraManager;
use crate::config::{ConfigManager, WindowSize};
use crate::hotkeys::{HotkeyAction, HotkeyManager};
use crate::platform::set_always_on_top;
use crate::tray::{TrayEvent, TrayManager};

#[derive(Debug, Clone)]
pub enum AppEvent {
    ShowWindow,
    HideWindow,
    ToggleCamera,
    SetAlwaysOnTop(bool),
    SetBorderless(bool),
    SelectCamera(usize),
    MoveWindowTop,
    MoveWindowBottom,
    MoveWindowLeft,
    MoveWindowRight,
    MoveWindowTopLeft,
    MoveWindowTopRight,
    MoveWindowBottomLeft,
    MoveWindowBottomRight,
    SetWindowSize(WindowSize),
    Quit,
}

enum WindowPosition {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

pub struct Application {
    event_loop: Option<EventLoop<AppEvent>>,
}

impl Application {
    pub fn new() -> Result<Self> {
        let event_loop = Some(EventLoopBuilder::with_user_event().build());
        Ok(Self { event_loop })
    }

    pub fn run(self) {
        let event_loop = self.event_loop.unwrap();

        let mut state = State::new(&event_loop).unwrap();

        event_loop.run(move |event, _, control_flow| {
            state.handle_event(event, control_flow);
        });
    }
}

struct State {
    camera: CameraManager,
    config: ConfigManager,
    tray: Option<TrayManager>,
    _hotkeys: Option<HotkeyManager>,
    window: Option<Arc<Window>>,
    pixels: Option<Pixels>,
    always_on_top: Arc<AtomicBool>,
    borderless: Arc<AtomicBool>,
    quit_requested: Arc<AtomicBool>,
    available_cameras: Vec<String>,
    current_window_size: WindowSize,
    actual_window_size: (u32, u32),
    /// Track the target size we're trying to set (to ignore spurious resize events on Wayland)
    pending_resize: Option<(u32, u32)>,
    /// Store the last valid frame to prevent flickering when no new frame is available
    last_frame: Option<image::RgbImage>,
    /// Flag to indicate pixels buffer needs resize (debounced)
    needs_resize: Option<(u32, u32)>,
    /// Cache for scaling lookup tables to avoid recomputation every frame
    /// Key is (src_width, dst_width)
    scale_cache_key: Option<(usize, usize)>,
    scale_cache_lookup: Vec<usize>,
    /// Frame timing for adaptive rendering
    last_frame_time: Instant,
}

impl State {
    fn new(event_loop: &EventLoop<AppEvent>) -> Result<Self> {
        info!("Initializing application state...");

        // Load config first to get camera settings
        debug!("Loading configuration...");
        let config_manager = ConfigManager::new();
        let config = config_manager.config();
        info!(
            "Configuration loaded (always_on_top: {}, start_minimized: {}, window_size: {:?})",
            config.always_on_top, config.start_minimized, config.window_size
        );

        // Create camera with settings from config
        debug!(
            "Creating camera with settings: frame_rate={}, resolution={}x{}",
            config.camera.frame_rate,
            config.camera.resolution_width,
            config.camera.resolution_height
        );
        let mut camera = CameraManager::with_settings(
            config.camera.frame_rate,
            (
                config.camera.resolution_width,
                config.camera.resolution_height,
            ),
        )?;

        let available_cameras = camera
            .available_cameras()
            .iter()
            .map(|c| c.name.clone())
            .collect::<Vec<_>>();
        info!("Found {} available cameras", available_cameras.len());
        for (idx, name) in available_cameras.iter().enumerate() {
            debug!("  Camera {}: '{}'", idx, name);
        }

        let always_on_top = Arc::new(AtomicBool::new(config.always_on_top));
        let borderless = Arc::new(AtomicBool::new(false));
        let quit_requested = Arc::new(AtomicBool::new(false));

        let current_window_size = config.window_size;
        let (window_width, window_height) = match current_window_size {
            WindowSize::Custom => {
                let w = config.custom_window_width;
                let h = config.custom_window_height;
                (w, h)
            }
            WindowSize::Fullscreen => (640, 480), // Default, will be overridden
            _ => current_window_size.dimensions(),
        };

        // If fullscreen, get the primary monitor size
        let (final_width, final_height) = if current_window_size == WindowSize::Fullscreen {
            // We'll set fullscreen after window creation
            (640, 480) // Default size, will be overridden
        } else {
            (window_width, window_height)
        };

        info!(
            "Window size configuration: {:?} -> {}x{}",
            current_window_size, final_width, final_height
        );

        let proxy = event_loop.create_proxy();
        let current_index = camera.current_camera_index();
        let is_streaming = camera.is_streaming();
        debug!(
            "Camera initial state: index={}, streaming={}",
            current_index, is_streaming
        );
        let always_on_top_value = always_on_top.load(Ordering::SeqCst);
        let borderless_value = borderless.load(Ordering::SeqCst);
        debug!(
            "Window state: always_on_top={}, borderless={}",
            always_on_top_value, borderless_value
        );

        let event_callback = Box::new(move |tray_event: TrayEvent| {
            debug!("Tray event received: {:?}", tray_event);
            let _ = proxy.send_event(match tray_event {
                TrayEvent::Show => AppEvent::ShowWindow,
                TrayEvent::Hide => AppEvent::HideWindow,
                TrayEvent::ToggleCamera => AppEvent::ToggleCamera,
                TrayEvent::ToggleAlwaysOnTop => AppEvent::SetAlwaysOnTop(!always_on_top_value),
                TrayEvent::ToggleBorderless => AppEvent::SetBorderless(!borderless_value),
                TrayEvent::SelectCamera(index) => AppEvent::SelectCamera(index),
                TrayEvent::SetWindowSize(size) => AppEvent::SetWindowSize(size),
                TrayEvent::Quit => AppEvent::Quit,
            });
        });

        debug!("Creating tray manager...");
        let tray = TrayManager::new(
            &available_cameras,
            current_index,
            is_streaming,
            always_on_top_value,
            borderless_value,
            event_callback,
        )?;
        info!("Tray manager created successfully");

        let hotkey_proxy = event_loop.create_proxy();
        // Clone the hotkeys config to pass to HotkeyManager
        let hotkey_config = config.hotkeys.clone();
        debug!(
            "Creating hotkey manager with {} hotkey bindings",
            hotkey_config.len()
        );
        let hotkeys = HotkeyManager::new(
            move |action| {
                debug!("Hotkey action triggered: {:?}", action);
                let event = match action {
                    HotkeyAction::ToggleCamera => AppEvent::ToggleCamera,
                    HotkeyAction::MoveTop => AppEvent::MoveWindowTop,
                    HotkeyAction::MoveBottom => AppEvent::MoveWindowBottom,
                    HotkeyAction::MoveLeft => AppEvent::MoveWindowLeft,
                    HotkeyAction::MoveRight => AppEvent::MoveWindowRight,
                    HotkeyAction::MoveTopLeft => AppEvent::MoveWindowTopLeft,
                    HotkeyAction::MoveTopRight => AppEvent::MoveWindowTopRight,
                    HotkeyAction::MoveBottomLeft => AppEvent::MoveWindowBottomLeft,
                    HotkeyAction::MoveBottomRight => AppEvent::MoveWindowBottomRight,
                };
                let _ = hotkey_proxy.send_event(event);
            },
            hotkey_config,
        )?;
        info!("Hotkey manager created successfully");

        debug!("Creating window with title 'Webcam Viewer'...");
        // Create the window
        let window = Arc::new(
            WindowBuilder::new()
                .with_title("Webcam Viewer")
                .with_inner_size(LogicalSize::new(final_width, final_height))
                .build(event_loop)?,
        );

        debug!(
            "Window created with initial logical size: {}x{}",
            final_width, final_height
        );

        // Set fullscreen if needed
        if current_window_size == WindowSize::Fullscreen {
            debug!("Setting window to fullscreen mode");
            window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
            // When entering fullscreen, we'll get a Resized event with the monitor size
        }

        // Set always on top from config
        if config.always_on_top {
            debug!("Setting always_on_top from config");
            set_always_on_top(&window, true);
        }

        // Create the pixels buffer with retry logic
        // On XWayland + release builds, the GPU surface may not be immediately
        // available. Retry a few times with a short delay.
        debug!("Creating pixels buffer ({}x{})", final_width, final_height);
        let pixels = {
            let mut last_err = None;
            let mut result = None;
            for attempt in 0..3 {
                let surface_texture = SurfaceTexture::new(final_width, final_height, &*window);
                match Pixels::new(final_width, final_height, surface_texture) {
                    Ok(p) => {
                        if attempt > 0 {
                            info!("Pixels buffer created on attempt {}", attempt + 1);
                        }
                        result = Some(p);
                        break;
                    }
                    Err(e) => {
                        warn!("Pixels creation attempt {} failed: {:?}", attempt + 1, e);
                        last_err = Some(e);
                        // Small delay before retry to let the display server settle
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
            }
            match result {
                Some(p) => p,
                None => return Err(last_err.unwrap().into()),
            }
        };
        debug!("Pixels buffer created successfully");

        // Start the camera
        debug!("Starting camera on index 0...");
        if let Err(e) = camera.start(0) {
            warn!("Failed to start camera: {:?}", e);
        } else {
            info!("Camera started successfully on index 0");
        }

        // Set initial visibility based on config
        if config.start_minimized {
            debug!("Setting window visibility to false (start_minimized)");
            window.set_visible(false);
        } else {
            debug!("Window will be visible on startup");
        }

        // Request initial redraw to ensure window is displayed
        window.request_redraw();

        debug!(
            "Window created with initial size: {}x{}",
            final_width, final_height
        );
        debug!(
            "actual_window_size initialized to: ({}, {})",
            final_width, final_height
        );
        debug!("current_window_size: {:?}", current_window_size);

        info!("Application state initialized successfully");
        Ok(Self {
            camera,
            config: config_manager,
            tray: Some(tray),
            _hotkeys: Some(hotkeys),
            window: Some(window),
            pixels: Some(pixels),
            always_on_top,
            borderless,
            quit_requested,
            available_cameras,
            current_window_size,
            actual_window_size: (final_width, final_height),
            pending_resize: None,
            last_frame: None,
            needs_resize: None,
            scale_cache_key: None,
            scale_cache_lookup: Vec::new(),
            last_frame_time: Instant::now(),
        })
    }

    fn resize_window(&mut self, size: WindowSize) {
        if let Some(window) = &self.window {
            if size == WindowSize::Fullscreen {
                debug!("Setting fullscreen mode via resize_window");
                window.set_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
                self.current_window_size = size;
                // Don't save config yet - wait for the actual Resized event with monitor size
                // Update config
                self.config.config_mut().window_size = size;
                if let Err(e) = self.config.save() {
                    error!("Failed to save config: {}", e);
                }
                return;
            }

            // Exit fullscreen if currently in it
            window.set_fullscreen(None);

            let (width, height) = size.dimensions();

            debug!("Resizing window to {}x{} via resize_window", width, height);

            // Set the pending resize to track what we're trying to set
            // This helps ignore spurious resize events on Wayland
            self.pending_resize = Some((width, height));

            // Set the inner size of the window
            window.set_inner_size(LogicalSize::new(width, height));

            // Use needs_resize flag for debounced resize instead of immediate recreation
            self.needs_resize = Some((width, height));

            self.current_window_size = size;

            // Request redraw to ensure the new size is applied
            window.request_redraw();

            // Update config
            self.config.config_mut().window_size = size;
            if let Err(e) = self.config.save() {
                error!("Failed to save config: {}", e);
            }
        }
    }

    fn move_window_to_position(&self, position: WindowPosition) {
        if let Some(window) = &self.window {
            // Note: On Wayland, window positioning is not supported by the protocol.
            // The compositor controls window positions. This call may be silently ignored.
            #[cfg(target_os = "linux")]
            {
                // Check if we're actually running on Wayland backend (not just that Wayland is available)
                // If GDK_BACKEND or WINIT_UNIX_BACKEND is set to x11, we're using X11 even if WAYLAND_DISPLAY is set
                let forced_x11 = std::env::var("GDK_BACKEND")
                    .map(|v| v == "x11")
                    .unwrap_or(false)
                    || std::env::var("WINIT_UNIX_BACKEND")
                        .map(|v| v == "x11")
                        .unwrap_or(false);
                let has_wayland = std::env::var("WAYLAND_DISPLAY").is_ok();

                // Only warn about Wayland if we're actually using Wayland (not forced X11)
                if has_wayland && !forced_x11 {
                    debug!("Note: Window positioning is not supported on Wayland. The compositor controls window positions.");
                }
            }

            let monitor = window
                .current_monitor()
                .unwrap_or_else(|| window.available_monitors().next().unwrap());

            let monitor_size = monitor.size();
            let monitor_pos = monitor.position();

            let window_size = window.outer_size();
            let window_width = window_size.width as i32;
            let window_height = window_size.height as i32;

            let monitor_width = monitor_size.width as i32;
            let monitor_height = monitor_size.height as i32;

            let new_pos = match position {
                WindowPosition::Top => PhysicalPosition::new(
                    monitor_pos.x + (monitor_width - window_width) / 2,
                    monitor_pos.y,
                ),
                WindowPosition::Bottom => PhysicalPosition::new(
                    monitor_pos.x + (monitor_width - window_width) / 2,
                    monitor_pos.y + monitor_height - window_height,
                ),
                WindowPosition::Left => PhysicalPosition::new(
                    monitor_pos.x,
                    monitor_pos.y + (monitor_height - window_height) / 2,
                ),
                WindowPosition::Right => PhysicalPosition::new(
                    monitor_pos.x + monitor_width - window_width,
                    monitor_pos.y + (monitor_height - window_height) / 2,
                ),
                WindowPosition::TopLeft => PhysicalPosition::new(monitor_pos.x, monitor_pos.y),
                WindowPosition::TopRight => PhysicalPosition::new(
                    monitor_pos.x + monitor_width - window_width,
                    monitor_pos.y,
                ),
                WindowPosition::BottomLeft => PhysicalPosition::new(
                    monitor_pos.x,
                    monitor_pos.y + monitor_height - window_height,
                ),
                WindowPosition::BottomRight => PhysicalPosition::new(
                    monitor_pos.x + monitor_width - window_width,
                    monitor_pos.y + monitor_height - window_height,
                ),
            };

            window.set_outer_position(new_pos);
        }
    }

    /// Optimized frame scaling using integer math and cached lookup tables
    /// This is a static method to avoid borrow checker issues
    #[inline]
    fn scale_frame(
        src: &[u8],
        src_width: usize,
        src_height: usize,
        dst: &mut [u8],
        dst_width: usize,
        dst_height: usize,
        x_lookup: &[usize],
    ) {
        // Process each row - y-scale computed per frame (cheap integer math)
        let y_scale = ((src_height << 16) / dst_height) as u32;
        for dst_y in 0..dst_height {
            let src_y = ((dst_y as u32 * y_scale) >> 16) as usize;
            let src_y = src_y.min(src_height - 1);
            let src_row_offset = src_y * src_width * 3;
            let dst_row_offset = dst_y * dst_width * 4;

            // Process all pixels in this row using the cached x_lookup
            for (dst_x, &src_x) in x_lookup.iter().enumerate() {
                let src_idx = src_row_offset + src_x * 3;
                let dst_byte = dst_row_offset + dst_x * 4;

                if dst_byte + 3 < dst.len() && src_idx + 2 < src.len() {
                    // Copy RGB values directly (faster than slice copy for 3 bytes)
                    dst[dst_byte] = src[src_idx];
                    dst[dst_byte + 1] = src[src_idx + 1];
                    dst[dst_byte + 2] = src[src_idx + 2];
                    dst[dst_byte + 3] = 255; // Alpha
                }
            }
        }
    }

    /// Get or create the X lookup table for scaling
    fn get_x_lookup(&mut self, src_width: usize, dst_width: usize) {
        let cache_key = (src_width, dst_width);
        if self.scale_cache_key != Some(cache_key) {
            // Cache miss - recompute lookup table
            let x_scale = ((src_width << 16) / dst_width) as u32;
            self.scale_cache_lookup = (0..dst_width)
                .map(|dst_x| {
                    let src_x = ((dst_x as u32 * x_scale) >> 16) as usize;
                    src_x.min(src_width - 1)
                })
                .collect();
            self.scale_cache_key = Some(cache_key);
        }
    }

    fn render_frame(&mut self) {
        // Process pending resize first (debounced)
        if let Some((new_width, new_height)) = self.needs_resize.take() {
            if new_width == 0 || new_height == 0 {
                warn!(
                    "Ignoring resize to invalid dimensions {}x{}",
                    new_width, new_height
                );
            } else if let Some(window) = &self.window {
                debug!(
                    "Processing debounced resize to {}x{}",
                    new_width, new_height
                );

                // Try to resize the existing surface first, then fall back to recreation
                let mut recreated = false;
                if let Some(pixels) = &mut self.pixels {
                    // Resize the surface texture to match the new window size
                    if pixels.resize_surface(new_width, new_height).is_err() {
                        debug!("Surface resize failed, will recreate Pixels buffer");
                    } else {
                        // Also resize the internal pixel buffer
                        if pixels.resize_buffer(new_width, new_height).is_err() {
                            debug!("Buffer resize failed, will recreate Pixels buffer");
                        } else {
                            self.actual_window_size = (new_width, new_height);
                            self.scale_cache_key = None;
                            self.scale_cache_lookup.clear();
                            recreated = true;
                            debug!(
                                "Pixels buffer resized in-place. actual_window_size = ({}, {})",
                                new_width, new_height
                            );
                        }
                    }
                }

                if !recreated {
                    // Full recreation as fallback
                    if let Some(old_pixels) = self.pixels.take() {
                        drop(old_pixels);
                    }

                    // Retry surface creation (XWayland can be flaky)
                    for attempt in 0..3 {
                        let surface_texture = SurfaceTexture::new(new_width, new_height, &**window);
                        match Pixels::new(new_width, new_height, surface_texture) {
                            Ok(new_pixels) => {
                                self.pixels = Some(new_pixels);
                                self.actual_window_size = (new_width, new_height);
                                self.scale_cache_key = None;
                                self.scale_cache_lookup.clear();
                                debug!(
                                    "Pixels buffer recreated (attempt {}). actual_window_size = ({}, {})",
                                    attempt + 1, new_width, new_height
                                );
                                break;
                            }
                            Err(e) => {
                                if attempt == 2 {
                                    error!(
                                        "Failed to create new Pixels buffer after 3 attempts: {:?}",
                                        e
                                    );
                                } else {
                                    warn!(
                                        "Pixels creation attempt {} failed: {:?}, retrying...",
                                        attempt + 1,
                                        e
                                    );
                                    std::thread::sleep(std::time::Duration::from_millis(50));
                                }
                            }
                        }
                    }
                }

                self.current_window_size = WindowSize::Custom;
            }
        }

        // Early return if no pixels buffer
        if self.pixels.is_none() {
            return;
        }

        if !self.camera.is_streaming() {
            // Camera not streaming - clear last frame and render black
            self.last_frame = None;
            if let Some(pixels) = &mut self.pixels {
                let frame_buffer = pixels.frame_mut();
                for chunk in frame_buffer.chunks_exact_mut(4) {
                    chunk.copy_from_slice(&[0u8, 0, 0, 255]);
                }
                pixels.render().ok();
            }
            return;
        }

        // Adaptive frame rate: skip frame if less than 8ms since last frame
        let elapsed = self.last_frame_time.elapsed();
        if elapsed < std::time::Duration::from_millis(8) {
            // Re-render last frame without polling camera
            // Extract frame dimensions first to avoid borrow conflicts
            let frame_dims = self
                .last_frame
                .as_ref()
                .map(|f| (f.width() as usize, f.height() as usize));

            if let Some((frame_width, frame_height)) = frame_dims {
                let (pixel_width, pixel_height) = self.actual_window_size;
                let pixel_width = pixel_width as usize;
                let pixel_height = pixel_height as usize;

                // Update lookup cache if needed
                self.get_x_lookup(frame_width, pixel_width);

                if let Some(pixels) = &mut self.pixels {
                    let frame_buffer = pixels.frame_mut();
                    let raw = self.last_frame.as_ref().unwrap().as_raw();
                    let x_lookup = &self.scale_cache_lookup;

                    Self::scale_frame(
                        raw,
                        frame_width,
                        frame_height,
                        frame_buffer,
                        pixel_width,
                        pixel_height,
                        x_lookup,
                    );

                    if let Err(e) = pixels.render() {
                        warn!("Render error (cached frame): {:?} - will retry", e);
                        // Surface may be lost, queue a resize to recreate it
                        self.needs_resize = Some(self.actual_window_size);
                    }
                }
                return;
            }
        }

        // Try to get a new frame from camera
        match self
            .camera
            .try_get_frame(std::time::Duration::from_millis(33))
        {
            Ok(Some(frame)) => {
                self.last_frame_time = Instant::now();

                let frame_width = frame.width() as usize;
                let frame_height = frame.height() as usize;

                let (pixel_width, pixel_height) = self.actual_window_size;
                let pixel_width = pixel_width as usize;
                let pixel_height = pixel_height as usize;

                // Update lookup cache if needed
                self.get_x_lookup(frame_width, pixel_width);

                // Store frame for reuse
                self.last_frame = Some(frame);

                if let Some(pixels) = &mut self.pixels {
                    let frame_buffer = pixels.frame_mut();
                    let raw = self.last_frame.as_ref().unwrap().as_raw();
                    let x_lookup = &self.scale_cache_lookup;

                    Self::scale_frame(
                        raw,
                        frame_width,
                        frame_height,
                        frame_buffer,
                        pixel_width,
                        pixel_height,
                        x_lookup,
                    );

                    if let Err(e) = pixels.render() {
                        warn!("Render error: {:?} - will recreate surface", e);
                        // Surface may be lost, queue a resize to recreate it
                        self.needs_resize = Some(self.actual_window_size);
                    }
                }
            }
            Ok(None) => {
                // No new frame available - reuse the last frame to prevent flickering
                // Extract frame dimensions first to avoid borrow conflicts
                let frame_dims = self
                    .last_frame
                    .as_ref()
                    .map(|f| (f.width() as usize, f.height() as usize));

                if let Some((frame_width, frame_height)) = frame_dims {
                    let (pixel_width, pixel_height) = self.actual_window_size;
                    let pixel_width = pixel_width as usize;
                    let pixel_height = pixel_height as usize;

                    // Update lookup cache if needed
                    self.get_x_lookup(frame_width, pixel_width);

                    if let Some(pixels) = &mut self.pixels {
                        let frame_buffer = pixels.frame_mut();
                        let raw = self.last_frame.as_ref().unwrap().as_raw();
                        let x_lookup = &self.scale_cache_lookup;

                        Self::scale_frame(
                            raw,
                            frame_width,
                            frame_height,
                            frame_buffer,
                            pixel_width,
                            pixel_height,
                            x_lookup,
                        );

                        if let Err(e) = pixels.render() {
                            warn!("Render error (last frame): {:?} - will recreate surface", e);
                            self.needs_resize = Some(self.actual_window_size);
                        }
                    }
                } else if let Some(pixels) = &mut self.pixels {
                    // No last frame available yet, render black screen
                    let frame_buffer = pixels.frame_mut();
                    for chunk in frame_buffer.chunks_exact_mut(4) {
                        chunk.copy_from_slice(&[0u8, 0, 0, 255]);
                    }
                    pixels.render().ok();
                }
            }
            Err(e) => {
                error!("Error getting frame: {:?}", e);
            }
        }
    }

    fn handle_event(&mut self, event: Event<AppEvent>, control_flow: &mut ControlFlow) {
        // Check if quit was requested from tray
        if self.quit_requested.load(Ordering::SeqCst) {
            let _ = self.camera.stop();
            *control_flow = ControlFlow::Exit;
            return;
        }

        // Use Poll for smooth video rendering - this is necessary for continuous frame processing
        *control_flow = ControlFlow::Poll;

        // Process GTK events on Linux (must be on main thread, non-blocking)
        #[cfg(target_os = "linux")]
        {
            let mut gtk_events_processed = 0;
            for _ in 0..2 {
                if !gtk::events_pending() {
                    break;
                }
                // Use main_iteration_do(false) for non-blocking iteration
                gtk::main_iteration_do(false);
                gtk_events_processed += 1;
            }
            if gtk_events_processed > 0 {
                debug!("Processed {} GTK events", gtk_events_processed);
            }
        }

        // Poll for tray menu events (non-blocking)
        if let Some(tray) = &self.tray {
            let receiver = tray_icon::menu::MenuEvent::receiver();
            match receiver.try_recv() {
                Ok(event) => {
                    debug!("Tray menu event received: id={}", event.id.0);
                    if let Some(tray_event) = tray.handle_menu_event(event.id.0.as_str()) {
                        debug!("Tray event mapped to: {:?}", tray_event);
                        tray.trigger_callback(tray_event);
                    } else {
                        warn!("Unknown tray menu event id: {}", event.id.0);
                    }
                }
                Err(crossbeam_channel::TryRecvError::Empty) => {
                    // No events available, this is normal
                }
                Err(e) => {
                    warn!("Error receiving tray menu event: {:?}", e);
                }
            }
        }

        match event {
            Event::WindowEvent { event, window_id } => {
                if let Some(window) = &self.window {
                    if window_id == window.id() {
                        match event {
                            WindowEvent::CloseRequested => {
                                // Close the app directly when X is clicked
                                let _ = self.camera.stop();
                                *control_flow = ControlFlow::Exit;
                            }
                            WindowEvent::KeyboardInput { .. } => {
                                // No hardcoded shortcuts - all keyboard shortcuts are handled via hotkeys.rs
                            }
                            WindowEvent::Resized(size) => {
                                // Handle window resize - queue resize for debouncing
                                let width = size.width;
                                let height = size.height;
                                debug!("Window resized to: {}x{}", width, height);

                                // Check if we have a pending programmatic resize
                                if let Some((pending_w, pending_h)) = self.pending_resize {
                                    // On Wayland, the compositor might send spurious resize events
                                    // with the old size. We need to ignore those and wait for
                                    // the correct size, or re-apply our desired size.
                                    if width != pending_w || height != pending_h {
                                        debug!(
                                            "Ignoring spurious resize {}x{} (expecting {}x{}). Re-applying desired size.",
                                            width, height, pending_w, pending_h
                                        );
                                        // Re-apply the desired size
                                        window
                                            .set_inner_size(LogicalSize::new(pending_w, pending_h));
                                        return;
                                    } else {
                                        // Got the expected size, clear the pending flag
                                        debug!(
                                            "Received expected resize to {}x{}",
                                            pending_w, pending_h
                                        );
                                        self.pending_resize = None;
                                    }
                                }

                                if width > 0 && height > 0 {
                                    // Queue resize for debounced processing instead of immediate recreation
                                    // This prevents issues during live window resizing
                                    self.needs_resize = Some((width, height));
                                    debug!(
                                        "Queued resize to {}x{} for next render cycle",
                                        width, height
                                    );
                                } else {
                                    warn!("Invalid resize dimensions: {}x{}", width, height);
                                }
                            }
                            WindowEvent::Destroyed => {}
                            _ => {}
                        }
                    }
                }
            }
            Event::UserEvent(app_event) => {
                self.handle_app_event(app_event);
            }
            Event::RedrawRequested(_) => {
                self.render_frame();
            }
            Event::RedrawEventsCleared => {
                // Request redraw if streaming - this creates a continuous render loop
                // The ControlFlow::Wait above will be overridden by the redraw request
                if self.camera.is_streaming() {
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
            }
            Event::LoopDestroyed => {}
            _ => {}
        }
    }

    fn handle_app_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::ShowWindow => {
                if let Some(window) = &self.window {
                    window.set_visible(true);
                }
            }
            AppEvent::HideWindow => {
                if let Some(window) = &self.window {
                    window.set_visible(false);
                }
                // Liberar buffers de imagen para ahorrar memoria cuando la ventana está oculta
                self.last_frame = None;
                // El buffer de pixels se mantiene para reaparecer rápidamente
            }
            AppEvent::ToggleCamera => {
                debug!("AppEvent::ToggleCamera received");
                let _ = self.camera.toggle();
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            AppEvent::SetAlwaysOnTop(enabled) => {
                info!("Setting always_on_top to {}", enabled);
                self.always_on_top.store(enabled, Ordering::SeqCst);
                if let Some(window) = &self.window {
                    set_always_on_top(window, enabled);
                }
                // Update config
                self.config.config_mut().always_on_top = enabled;
                if let Err(e) = self.config.save() {
                    error!("Failed to save config: {}", e);
                }
            }
            AppEvent::SetBorderless(enabled) => {
                info!("Setting borderless to {}", enabled);
                self.borderless.store(enabled, Ordering::SeqCst);
                if let Some(window) = &self.window {
                    window.set_decorations(!enabled);
                }
            }
            AppEvent::SelectCamera(index) => {
                info!("Selecting camera index {}", index);
                if index < self.available_cameras.len() {
                    let _ = self.camera.set_camera(index);
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                } else {
                    warn!(
                        "Camera index {} out of bounds (max: {})",
                        index,
                        self.available_cameras.len()
                    );
                }
            }
            AppEvent::MoveWindowTop => {
                debug!("Moving window to top");
                self.move_window_to_position(WindowPosition::Top);
            }
            AppEvent::MoveWindowBottom => {
                debug!("Moving window to bottom");
                self.move_window_to_position(WindowPosition::Bottom);
            }
            AppEvent::MoveWindowLeft => {
                debug!("Moving window to left");
                self.move_window_to_position(WindowPosition::Left);
            }
            AppEvent::MoveWindowRight => {
                debug!("Moving window to right");
                self.move_window_to_position(WindowPosition::Right);
            }
            AppEvent::MoveWindowTopLeft => {
                debug!("Moving window to top-left");
                self.move_window_to_position(WindowPosition::TopLeft);
            }
            AppEvent::MoveWindowTopRight => {
                debug!("Moving window to top-right");
                self.move_window_to_position(WindowPosition::TopRight);
            }
            AppEvent::MoveWindowBottomLeft => {
                debug!("Moving window to bottom-left");
                self.move_window_to_position(WindowPosition::BottomLeft);
            }
            AppEvent::MoveWindowBottomRight => {
                debug!("Moving window to bottom-right");
                self.move_window_to_position(WindowPosition::BottomRight);
            }
            AppEvent::SetWindowSize(size) => {
                info!("Setting window size to {:?}", size);
                self.resize_window(size);
            }
            AppEvent::Quit => {
                info!("Quit requested");
                self.quit_requested.store(true, Ordering::SeqCst);
                let _ = self.camera.stop();
            }
        }
    }
}
