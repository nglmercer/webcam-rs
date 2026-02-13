use anyhow::Result;
use log::{error, info, warn};
use minifb::{Scale, ScaleMode, Window, WindowOptions};
use std::sync::{
    atomic::{Ordering},
};
use std::time::{Duration, Instant};

use crate::ui::events::{AppEvent, WindowPosition};
use crate::ui::state::State;
use crate::ui::window_manager::WindowManager;

/// Maximum time without receiving a new frame before attempting camera recovery
const FRAME_TIMEOUT: Duration = Duration::from_secs(5);
/// Minimum time between camera recovery attempts
const RECOVERY_COOLDOWN: Duration = Duration::from_secs(2);

pub struct Application {
    window: Window,
    state: State,
    event_receiver: crossbeam_channel::Receiver<AppEvent>,
    window_manager: WindowManager,
    /// Time of last successful frame received
    last_successful_frame_time: Instant,
    /// Time of last camera recovery attempt
    last_recovery_attempt: Option<Instant>,
    /// Number of frames to skip before saving window size changes
    /// This prevents overwriting saved config during window initialization
    init_frame_count: u32,
    /// Track whether initialization is complete (after first save)
    init_complete: bool,
}

impl Application {
    pub fn new() -> Result<Self> {
        let (sender, receiver) = crossbeam_channel::unbounded();
        let state = State::new(sender.clone())?;

        // Initialize window with current configuration
        let (width, height) = state.actual_window_size;
        info!("Creating window with size: {}x{}", width, height);
        
        let mut window_options = WindowOptions::default();
        window_options.resize = true;
        window_options.scale = Scale::X1; // Use 1:1 scaling to prevent DPI scaling issues
        window_options.scale_mode = ScaleMode::Stretch; // Matches previous behavior
        window_options.borderless = state.borderless.load(Ordering::SeqCst);
        window_options.topmost = state.always_on_top.load(Ordering::SeqCst);

        let mut window = Window::new(
            "Webcam Viewer",
            width,
            height,
            window_options,
        )?;

        // Set initial position if possible (minifb 0.23+ supports set_position)
        // Note: minifb window positioning is best-effort
        window.set_target_fps(60);

        let mut window_manager = WindowManager::new();
        
        // Restore window position from config if available
        let saved_position = state.config.config().window_x.zip(state.config.config().window_y);
        if let Some((x, y)) = saved_position {
            window_manager.set_position_coords(&window, x, y);
        }

        // Note: Window size is already set during window creation from state.actual_window_size
        // which correctly reads from config (including custom_window_width/height for Custom size)
        // No need to call set_size here as it may interfere with the window manager

        Ok(Self {
            window,
            state,
            event_receiver: receiver,
            window_manager,
            last_successful_frame_time: Instant::now(),
            last_recovery_attempt: None,
            init_frame_count: 0,
            init_complete: false,
        })
    }

    pub fn run(mut self) {
        // Initial setup for always on top if configured
        if self.state.always_on_top.load(Ordering::SeqCst) {
            self.window_manager.set_always_on_top(&mut self.window, true);
        }

        while self.window.is_open() && !self.state.quit_requested.load(Ordering::SeqCst) {
            // Process GTK events (Tray)
            #[cfg(target_os = "linux")]
            {
                let mut _gtk_events_processed = 0;
                for _ in 0..5 { // Process a few events per frame
                    if !gtk::events_pending() {
                        break;
                    }
                    gtk::main_iteration_do(false);
                    _gtk_events_processed += 1;
                }
            }

            // Process Tray Events (via channel from GTK thread/callback)
            // Also hotkey events come through here
            while let Ok(event) = self.event_receiver.try_recv() {
                self.handle_app_event(event);
            }

            // Check channel for Tray Menu events (minifb doesn't manage this, but tray-icon might have its own internal channel)
            if let Some(tray) = &self.state.tray {
                let receiver = tray_icon::menu::MenuEvent::receiver();
                while let Ok(event) = receiver.try_recv() {
                    if let Some(tray_event) = tray.handle_menu_event(event.id.0.as_str()) {
                         tray.trigger_callback(tray_event);
                    }
                }
            }

            // Render
            self.render_frame();

            // Skip first few frames to allow window manager to settle
            // This prevents overwriting saved config during window initialization
            const INIT_FRAMES_TO_SKIP: u32 = 30; // ~0.5 seconds at 60fps
            if self.init_frame_count < INIT_FRAMES_TO_SKIP {
                self.init_frame_count += 1;
                // Update actual_window_size for rendering, but don't save to config
                let (new_w, new_h) = self.window.get_size();
                if (new_w, new_h) != self.state.actual_window_size {
                    log::debug!("Window size changed during init: {}x{} -> {}x{}, not saving", 
                        self.state.actual_window_size.0, self.state.actual_window_size.1, new_w, new_h);
                    self.state.actual_window_size = (new_w, new_h);
                }
            } else if !self.init_complete {
                // Initialization just completed - save the actual window size to config
                // This ensures the config reflects the final window size after auto-resize during init
                let (new_w, new_h) = self.window.get_size();
                log::info!("Initialization complete, saving window size {}x{} to config", new_w, new_h);
                self.state.actual_window_size = (new_w, new_h);
                self.state.config.config_mut().custom_window_width = new_w as u32;
                self.state.config.config_mut().custom_window_height = new_h as u32;
                self.state.config.config_mut().window_size = crate::config::WindowSize::Custom;
                let _ = self.state.config.save();
                self.init_complete = true;
            } else {
                // Handle window resize from minifb (only after initialization)
                let (new_w, new_h) = self.window.get_size();
                if (new_w, new_h) != self.state.actual_window_size {
                     log::info!("Window resized by user: {}x{} -> {}x{}", 
                         self.state.actual_window_size.0, self.state.actual_window_size.1, new_w, new_h);
                     self.state.actual_window_size = (new_w, new_h);
                     // Save custom window size on resize
                     self.state.config.config_mut().custom_window_width = new_w as u32;
                     self.state.config.config_mut().custom_window_height = new_h as u32;
                     self.state.config.config_mut().window_size = crate::config::WindowSize::Custom;
                     let _ = self.state.config.save();
                }
            }

            self.window.update();
        }
        
        // Save window position on exit
        if let Some((x, y)) = self.window_manager.get_last_position() {
            self.state.config.config_mut().window_x = Some(x);
            self.state.config.config_mut().window_y = Some(y);
            let _ = self.state.config.save();
        }
    }

    fn render_frame(&mut self) {
        let (width, height) = self.state.actual_window_size;
        if width == 0 || height == 0 { return; }

        if self.state.buffer.len() != width * height {
             self.state.buffer.resize(width * height, 0);
        }
        
        // Attempt to fetch frame if streaming
        if self.state.camera.is_streaming() {
             match self.state.camera.try_get_frame(Duration::from_millis(16)) {
                 Ok(Some(frame)) => {
                     self.state.last_frame = Some(frame);
                     self.state.last_frame_time = Instant::now();
                     self.last_successful_frame_time = Instant::now();
                 }
                 Ok(None) => {
                     // Check if we need to attempt camera recovery
                     let time_since_last_frame = Instant::now().duration_since(self.last_successful_frame_time);
                     
                     if time_since_last_frame > FRAME_TIMEOUT {
                         // Too long without a frame - check if we can attempt recovery
                         let can_retry = match self.last_recovery_attempt {
                             Some(last_attempt) => {
                                 Instant::now().duration_since(last_attempt) > RECOVERY_COOLDOWN
                             }
                             None => true,
                         };
                         
                         if can_retry {
                             warn!("No frames received for {:?}, attempting camera recovery", time_since_last_frame);
                             self.last_recovery_attempt = Some(Instant::now());
                             
                             // Try to restart the camera
                             let current_index = self.state.camera.current_camera_index();
                             if let Err(e) = self.state.camera.stop() {
                                 error!("Failed to stop camera during recovery: {:?}", e);
                             }
                             
                             // Small delay before restarting
                             std::thread::sleep(Duration::from_millis(100));
                             
                             if let Err(e) = self.state.camera.start(current_index) {
                                 error!("Failed to restart camera during recovery: {:?}", e);
                             } else {
                                 info!("Camera recovery successful");
                                 self.last_successful_frame_time = Instant::now();
                             }
                         }
                     }
                     // No new frame, reuse last
                 }
                 Err(e) => {
                     error!("Camera error: {:?}", e);
                 }
             }
        } else {
             // Not streaming, fill black
             self.state.buffer.fill(0xFF000000); // Black ARGB
             self.window.update_with_buffer(&self.state.buffer, width, height).ok();
             return;
        }

        // Draw last frame if available
        if let Some(frame) = &self.state.last_frame {
            // We need to scale or stretch the frame to the buffer
            // Since minifb does stretching for us if we give it a buffer of a different size,
            // we have two options:
            // 1. Resize buffer to match camera frame, and let minifb stretch to window.
            // 2. Resize buffer to match window, and manually scale camera frame to buffer.
            
            // Using Option 1 is faster and simpler (minifb/hardware scaling or fast software scaling).
            // But we need to update the buffer size passed to update_with_buffer.
            
            let frame_width = frame.width() as usize;
            let frame_height = frame.height() as usize;
            
            // Re-allocate buffer only if frame size changes (unlikely for webcam)
            if self.state.buffer.len() != frame_width * frame_height {
                self.state.buffer.resize(frame_width * frame_height, 0);
            }
            
            // Convert RGB to u32 ARGB
            let src = frame.as_raw();
            for (i, pixel) in self.state.buffer.iter_mut().enumerate() {
                 let r = src[i * 3] as u32;
                 let g = src[i * 3 + 1] as u32;
                 let b = src[i * 3 + 2] as u32;
                 *pixel = 0xFF000000 | (r << 16) | (g << 8) | b;
            }
            
            // Pass the frame-sized buffer to minifb, which will stretch it to the window size
            self.window.update_with_buffer(&self.state.buffer, frame_width, frame_height).ok();
            
        } else {
             // No frame yet
             self.state.buffer.fill(0xFF000000);
             self.window.update_with_buffer(&self.state.buffer, width, height).ok();
        }
    }

    fn handle_app_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::ShowWindow => {
                 // minifb doesn't strictly support "hiding" in the same way, but we can minimize or just keep running.
                 // Actually there isn't a generic cross-platform "hide" method in basic minifb. 
                 // We can try to rely on OS specific hacks or just not render?
                 // For now, let's just make sure it's updated. 
                 // Note: minifb doesn't expose set_visible easily. 
                 // We might have to recreate the window or accept limitation.
                 // However, "restore" logic is usually implied.
            }
            AppEvent::HideWindow => {
                 // Can't easily hide.
            }
            AppEvent::ToggleCamera => {
                let _ = self.state.camera.toggle();
            }
            AppEvent::SetAlwaysOnTop(enabled) => {
                self.state.always_on_top.store(enabled, Ordering::SeqCst);
                self.window_manager.set_always_on_top(&mut self.window, enabled);
                
                // Update tray menu checkbox
                if let Some(tray) = &self.state.tray {
                    tray.set_always_on_top(enabled);
                }
                
                self.state.config.config_mut().always_on_top = enabled;
                let _ = self.state.config.save();
            }
            AppEvent::SetBorderless(enabled) => {
                 // Runtime switching of borderless is tricky in minifb (requires recreation usually).
                 // But we can update state.
                 self.state.borderless.store(enabled, Ordering::SeqCst);
                 
                 // Update tray menu checkbox
                 if let Some(tray) = &self.state.tray {
                     tray.set_borderless(enabled);
                 }
                 
                 // Note: Does not apply immediately without window recreation in most minifb backends
                 warn!("SetBorderless not effective immediately in this simplified backend");
            }
            AppEvent::SelectCamera(index) => {
                if index < self.state.available_cameras.len() {
                    let _ = self.state.camera.set_camera(index);
                    
                    // Update tray menu checkbox
                    if let Some(tray) = &self.state.tray {
                        tray.set_selected_camera(index);
                    }
                }
            }
            AppEvent::MoveWindowTop | AppEvent::MoveWindowBottom | 
            AppEvent::MoveWindowLeft | AppEvent::MoveWindowRight |
            AppEvent::MoveWindowTopLeft | AppEvent::MoveWindowTopRight |
            AppEvent::MoveWindowBottomLeft | AppEvent::MoveWindowBottomRight => {
                let pos_enum = match event {
                    AppEvent::MoveWindowTop => WindowPosition::Top,
                    AppEvent::MoveWindowBottom => WindowPosition::Bottom,
                    AppEvent::MoveWindowLeft => WindowPosition::Left,
                    AppEvent::MoveWindowRight => WindowPosition::Right,
                    AppEvent::MoveWindowTopLeft => WindowPosition::TopLeft,
                    AppEvent::MoveWindowTopRight => WindowPosition::TopRight,
                    AppEvent::MoveWindowBottomLeft => WindowPosition::BottomLeft,
                    AppEvent::MoveWindowBottomRight => WindowPosition::BottomRight,
                    _ => unreachable!(),
                };
                self.window_manager.set_position(&mut self.window, pos_enum);
                
                // Save window position to config
                if let Some((x, y)) = self.window_manager.get_last_position() {
                    self.state.config.config_mut().window_x = Some(x);
                    self.state.config.config_mut().window_y = Some(y);
                    let _ = self.state.config.save();
                }
            }
            AppEvent::SetWindowSize(size) => {
                self.state.current_window_size = size;
                self.window_manager.set_size(&self.window, size);

                // Update tray menu checkbox
                if let Some(tray) = &self.state.tray {
                    tray.set_window_size(size);
                }

                // Update config and save
                self.state.config.config_mut().window_size = size;
                let (w, h) = size.dimensions();
                if w > 0 && h > 0 {
                    self.state.actual_window_size = (w as usize, h as usize);
                    // Also save custom dimensions for restoration
                    self.state.config.config_mut().custom_window_width = w;
                    self.state.config.config_mut().custom_window_height = h;
                }
                let _ = self.state.config.save();
            }
            AppEvent::Quit => {
                self.state.quit_requested.store(true, Ordering::SeqCst);
                let _ = self.state.camera.stop();
            }
        }
    }
}
