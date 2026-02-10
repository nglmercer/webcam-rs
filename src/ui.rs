use anyhow::Result;
use pixels::{Pixels, SurfaceTexture};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use winit::{
    dpi::{LogicalSize, PhysicalPosition},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopBuilder},
    window::{Window, WindowBuilder},
};

use crate::camera::CameraManager;
use crate::config::ConfigManager;
use crate::hotkeys::{HotkeyAction, HotkeyManager};
use crate::platform::set_always_on_top;
use crate::tray::{TrayManager, TrayEvent};

#[derive(Debug, Clone)]
pub enum AppEvent {
    ShowWindow,
    HideWindow,
    ToggleCamera,
    SetAlwaysOnTop(bool),
    SelectCamera(usize),
    MoveWindowTop,
    MoveWindowBottom,
    MoveWindowLeft,
    MoveWindowRight,
    Quit,
}

enum WindowPosition {
    Top,
    Bottom,
    Left,
    Right,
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
    _config: ConfigManager,
    _tray: Option<TrayManager>,
    _hotkeys: Option<HotkeyManager>,
    window: Option<Arc<Window>>,
    pixels: Option<Pixels>,
    always_on_top: Arc<AtomicBool>,
    quit_requested: Arc<AtomicBool>,
    available_cameras: Vec<String>,
}

impl State {
    fn new(event_loop: &EventLoop<AppEvent>) -> Result<Self> {
        let mut camera = CameraManager::new()?;
        let available_cameras = camera
            .available_cameras()
            .iter()
            .map(|c| c.name.clone())
            .collect::<Vec<_>>();
        
        let always_on_top = Arc::new(AtomicBool::new(false));
        let quit_requested = Arc::new(AtomicBool::new(false));
        
        let proxy = event_loop.create_proxy();
        let current_index = camera.current_camera_index();
        let is_streaming = camera.is_streaming();
        let always_on_top_value = always_on_top.load(Ordering::SeqCst);
        
        let event_callback = Box::new(move |tray_event: TrayEvent| {
            let _ = proxy.send_event(match tray_event {
                TrayEvent::Show => AppEvent::ShowWindow,
                TrayEvent::Hide => AppEvent::HideWindow,
                TrayEvent::ToggleCamera => AppEvent::ToggleCamera,
                TrayEvent::ToggleAlwaysOnTop => AppEvent::SetAlwaysOnTop(!always_on_top_value),
                TrayEvent::SelectCamera(index) => AppEvent::SelectCamera(index),
                TrayEvent::Quit => AppEvent::Quit,
            });
        });
        
        let tray = TrayManager::new(
            &available_cameras,
            current_index,
            is_streaming,
            always_on_top_value,
            event_callback,
        )?;
        
        let hotkey_proxy = event_loop.create_proxy();
        let hotkeys = HotkeyManager::new(move |action| {
            let event = match action {
                HotkeyAction::ToggleCamera => AppEvent::ToggleCamera,
                HotkeyAction::MoveTop => AppEvent::MoveWindowTop,
                HotkeyAction::MoveBottom => AppEvent::MoveWindowBottom,
                HotkeyAction::MoveLeft => AppEvent::MoveWindowLeft,
                HotkeyAction::MoveRight => AppEvent::MoveWindowRight,
            };
            let _ = hotkey_proxy.send_event(event);
        })?;
        
        // Create the window
        let window = Arc::new(
            WindowBuilder::new()
                .with_title("Webcam Viewer")
                .with_inner_size(LogicalSize::new(640, 480))
                .build(event_loop)?,
        );
        
        // Create the pixels buffer
        let surface_texture = SurfaceTexture::new(640, 480, &*window);
        let pixels = Pixels::new(640, 480, surface_texture)?;
        
        // Start the camera
        camera.start(0).ok();
        
        Ok(Self {
            camera,
            _config: ConfigManager::new(),
            _tray: Some(tray),
            _hotkeys: Some(hotkeys),
            window: Some(window),
            pixels: Some(pixels),
            always_on_top,
            quit_requested,
            available_cameras,
        })
    }

    fn move_window_to_position(&self, position: WindowPosition) {
        if let Some(window) = &self.window {
            let monitor = window.current_monitor().unwrap_or_else(|| {
                window.available_monitors().next().unwrap()
            });
            
            let monitor_size = monitor.size();
            let monitor_pos = monitor.position();
            
            let window_size = window.outer_size();
            let window_width = window_size.width as i32;
            let window_height = window_size.height as i32;
            
            let monitor_width = monitor_size.width as i32;
            let monitor_height = monitor_size.height as i32;
            
            let new_pos = match position {
                WindowPosition::Top => {
                    PhysicalPosition::new(
                        monitor_pos.x + (monitor_width - window_width) / 2,
                        monitor_pos.y,
                    )
                }
                WindowPosition::Bottom => {
                    PhysicalPosition::new(
                        monitor_pos.x + (monitor_width - window_width) / 2,
                        monitor_pos.y + monitor_height - window_height,
                    )
                }
                WindowPosition::Left => {
                    PhysicalPosition::new(
                        monitor_pos.x,
                        monitor_pos.y + (monitor_height - window_height) / 2,
                    )
                }
                WindowPosition::Right => {
                    PhysicalPosition::new(
                        monitor_pos.x + monitor_width - window_width,
                        monitor_pos.y + (monitor_height - window_height) / 2,
                    )
                }
            };
            
            window.set_outer_position(new_pos);
        }
    }

    fn render_frame(&mut self) {
        if let Some(pixels) = &mut self.pixels {
            if self.camera.is_streaming() {
                match self.camera.try_get_frame(std::time::Duration::from_millis(100)) {
                    Ok(Some(frame)) => {
                        let frame_buffer = pixels.frame_mut();
                        let frame_width = frame.width() as usize;
                        let frame_height = frame.height() as usize;
                        let raw = frame.as_raw();
                        
                        let pixel_width = 640usize;
                        let pixel_height = 480usize;
                        
                        // Clear the buffer first
                        for chunk in frame_buffer.chunks_exact_mut(4) {
                            chunk[0] = 0;
                            chunk[1] = 0;
                            chunk[2] = 0;
                            chunk[3] = 255;
                        }
                        
                        // Calculate scaling ratios
                        let x_ratio = frame_width as f64 / pixel_width as f64;
                        let y_ratio = frame_height as f64 / pixel_height as f64;
                        
                        // Copy frame data with proper nearest-neighbor scaling
                        for dst_y in 0..pixel_height {
                            for dst_x in 0..pixel_width {
                                // Calculate source coordinates using nearest-neighbor
                                let src_x = (dst_x as f64 * x_ratio) as usize;
                                let src_y = (dst_y as f64 * y_ratio) as usize;
                                
                                // Clamp to source bounds
                                let src_x = src_x.min(frame_width - 1);
                                let src_y = src_y.min(frame_height - 1);
                                
                                let src_idx = (src_y * frame_width + src_x) * 3;
                                let dst_idx = dst_y * pixel_width + dst_x;
                                let dst_byte = dst_idx * 4;
                                
                                if dst_byte + 3 < frame_buffer.len() && src_idx + 2 < raw.len() {
                                    frame_buffer[dst_byte] = raw[src_idx];
                                    frame_buffer[dst_byte + 1] = raw[src_idx + 1];
                                    frame_buffer[dst_byte + 2] = raw[src_idx + 2];
                                    frame_buffer[dst_byte + 3] = 255;
                                }
                            }
                        }
                        
                        pixels.render().ok();
                    }
                    Ok(None) => {}
                    Err(e) => {
                        eprintln!("Error getting frame: {:?}", e);
                    }
                }
            } else {
                let frame_buffer = pixels.frame_mut();
                for chunk in frame_buffer.chunks_exact_mut(4) {
                    chunk[0] = 0;
                    chunk[1] = 0;
                    chunk[2] = 0;
                    chunk[3] = 255;
                }
                pixels.render().ok();
            }
        }
    }

    fn handle_event(&mut self, event: Event<AppEvent>, control_flow: &mut ControlFlow) {
        match event {
            Event::WindowEvent { event, window_id } => {
                if let Some(window) = &self.window {
                    if window_id == window.id() {
                        match event {
                            WindowEvent::CloseRequested => {
                                if self.quit_requested.load(Ordering::SeqCst) {
                                    let _ = self.camera.stop();
                                    *control_flow = ControlFlow::Exit;
                                } else {
                                    window.set_visible(false);
                                }
                            }
                            WindowEvent::KeyboardInput { input, .. } => {
                                use winit::event::VirtualKeyCode;
                                if let Some(VirtualKeyCode::F9) = input.virtual_keycode {
                                    let _ = self.camera.toggle();
                                }
                            }
                            WindowEvent::Resized(_) => {}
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
            }
            AppEvent::ToggleCamera => {
                let _ = self.camera.toggle();
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            AppEvent::SetAlwaysOnTop(enabled) => {
                self.always_on_top.store(enabled, Ordering::SeqCst);
                if let Some(window) = &self.window {
                    set_always_on_top(window, enabled);
                }
            }
            AppEvent::SelectCamera(index) => {
                if index < self.available_cameras.len() {
                    let _ = self.camera.set_camera(index);
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
            }
            AppEvent::MoveWindowTop => {
                self.move_window_to_position(WindowPosition::Top);
            }
            AppEvent::MoveWindowBottom => {
                self.move_window_to_position(WindowPosition::Bottom);
            }
            AppEvent::MoveWindowLeft => {
                self.move_window_to_position(WindowPosition::Left);
            }
            AppEvent::MoveWindowRight => {
                self.move_window_to_position(WindowPosition::Right);
            }
            AppEvent::Quit => {
                self.quit_requested.store(true, Ordering::SeqCst);
                let _ = self.camera.stop();
                if let Some(window) = &self.window {
                    window.set_visible(false);
                }
            }
        }
    }
}
