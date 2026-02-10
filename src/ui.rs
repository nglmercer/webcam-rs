use anyhow::Result;
use pixels::{Pixels, SurfaceTexture};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use winit::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::Window,
};

use crate::camera::CameraManager;
use crate::config::ConfigManager;
use crate::hotkeys::HotkeyManager;
use crate::platform::set_always_on_top;
use crate::tray::{TrayManager, TrayEvent};

#[derive(Debug, Clone)]
pub enum AppEvent {
    ShowWindow,
    HideWindow,
    ToggleCamera,
    SetAlwaysOnTop(bool),
    SelectCamera(usize),
    Quit,
}

pub struct Application {
    event_loop: Option<EventLoop<AppEvent>>,
}

impl Application {
    pub fn new() -> Result<Self> {
        let event_loop = Some(EventLoop::with_user_event());
        Ok(Self { event_loop })
    }

    pub fn run(self) {
        let event_loop = self.event_loop.unwrap();
        
        let mut state = State::new().unwrap();
        
        event_loop.run(move |event, _, control_flow| {
            state.handle_event(event, control_flow);
        });
    }
}

struct State {
    camera: CameraManager,
    config: ConfigManager,
    tray: Option<TrayManager>,
    hotkeys: Option<HotkeyManager>,
    window: Option<Arc<Window>>,
    pixels: Option<Pixels>,
    always_on_top: Arc<AtomicBool>,
    quit_requested: Arc<AtomicBool>,
    event_proxy: EventLoop<AppEvent>,
    available_cameras: Vec<String>,
}

impl State {
    fn new() -> Result<Self> {
        let camera = CameraManager::new()?;
        let available_cameras = camera
            .available_cameras()
            .iter()
            .map(|c| c.name.clone())
            .collect::<Vec<_>>();
        
        let always_on_top = Arc::new(AtomicBool::new(false));
        let quit_requested = Arc::new(AtomicBool::new(false));
        
        Ok(Self {
            camera,
            config: ConfigManager::new(),
            tray: None,
            hotkeys: None,
            window: None,
            pixels: None,
            always_on_top: always_on_top.clone(),
            quit_requested,
            event_proxy: EventLoop::with_user_event(),
            available_cameras,
        })
    }

    fn setup(&mut self, event_loop: &EventLoop<AppEvent>) -> Result<()> {
        let window = Arc::new(Window::new(&event_loop)?);
        
        self.window = Some(window.clone());
        
        self.init_pixels(window)?;
        
        let proxy = event_loop.create_proxy();
        self.event_proxy = EventLoop::with_user_event();
        
        let current_index = self.camera.current_camera_index();
        let is_streaming = self.camera.is_streaming();
        let always_on_top = self.always_on_top.load(Ordering::SeqCst);
        
        let event_callback = Box::new(move |tray_event: TrayEvent| {
            let _ = proxy.send_event(match tray_event {
                TrayEvent::Show => AppEvent::ShowWindow,
                TrayEvent::Hide => AppEvent::HideWindow,
                TrayEvent::ToggleCamera => AppEvent::ToggleCamera,
                TrayEvent::ToggleAlwaysOnTop => AppEvent::SetAlwaysOnTop(!always_on_top),
                TrayEvent::SelectCamera(index) => AppEvent::SelectCamera(index),
                TrayEvent::Quit => AppEvent::Quit,
            });
        });
        
        let tray = TrayManager::new(
            &self.available_cameras,
            current_index,
            is_streaming,
            always_on_top,
            event_callback,
        )?;
        self.tray = Some(tray);
        
        let hotkey_proxy = event_loop.create_proxy();
        let hotkeys = HotkeyManager::new(move || {
            let _ = hotkey_proxy.send_event(AppEvent::ToggleCamera);
        })?;
        self.hotkeys = Some(hotkeys);
        
        Ok(())
    }

    fn init_pixels(&mut self, window: Arc<Window>) -> Result<()> {
        let width = 640;
        let height = 480;
        
        let surface_texture = SurfaceTexture::new(width, height, &*window);
        let pixels = Pixels::new(width, height, surface_texture)?;
        
        self.pixels = Some(pixels);
        Ok(())
    }

    fn render_frame(&mut self) {
        if let Some(pixels) = &mut self.pixels {
            if self.camera.is_streaming() {
                match self.camera.try_get_frame(std::time::Duration::from_millis(100)) {
                    Ok(Some(frame)) => {
                        let frame_buffer = pixels.frame_mut();
                        let raw = frame.as_raw();
                        
                        for (i, chunk) in frame_buffer.chunks_exact_mut(4).enumerate() {
                            let idx = i * 3;
                            if idx + 2 < raw.len() {
                                chunk[0] = raw[idx];
                                chunk[1] = raw[idx + 1];
                                chunk[2] = raw[idx + 2];
                                chunk[3] = 255;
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
            AppEvent::Quit => {
                self.quit_requested.store(true, Ordering::SeqCst);
                let _ = self.camera.stop();
                if let Some(window) = &self.window {
                    window.set_visible(false);
                }
            }
        }
    }

    fn handle_tray_event(&mut self, event: crate::tray::TrayEvent) {
        match event {
            crate::tray::TrayEvent::Show => {
                if let Some(window) = &self.window {
                    window.set_visible(true);
                }
            }
            crate::tray::TrayEvent::Hide => {
                if let Some(window) = &self.window {
                    window.set_visible(false);
                }
            }
            crate::tray::TrayEvent::ToggleCamera => {
                let _ = self.camera.toggle();
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            crate::tray::TrayEvent::ToggleAlwaysOnTop => {
                let enabled = !self.always_on_top.load(Ordering::SeqCst);
                self.always_on_top.store(enabled, Ordering::SeqCst);
                if let Some(window) = &self.window {
                    set_always_on_top(window, enabled);
                }
            }
            crate::tray::TrayEvent::SelectCamera(index) => {
                if index < self.available_cameras.len() {
                    let _ = self.camera.set_camera(index);
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
            }
            crate::tray::TrayEvent::Quit => {
                self.quit_requested.store(true, Ordering::SeqCst);
                let _ = self.camera.stop();
                if let Some(window) = &self.window {
                    window.set_visible(false);
                }
            }
        }
    }
}
