use anyhow::Result;
use nokhwa::Camera;
use nokhwa::utils::{CameraIndex, RequestedFormat, RequestedFormatType, FrameFormat};
use std::sync::mpsc::{RecvTimeoutError};
use std::time::Duration;
use image::RgbImage;

#[derive(Debug, Clone)]
pub struct CameraInfo {
    pub index: usize,
    pub name: String,
}

pub struct CameraManager {
    camera: Option<Camera>,
    is_streaming: bool,
    current_index: usize,
    available_cameras: Vec<CameraInfo>,
    frame_rx: Option<std::sync::mpsc::Receiver<RgbImage>>,
}

impl CameraManager {
    pub fn new() -> Result<Self> {
        let available_cameras = Self::enumerate_cameras()?;
        
        Ok(Self {
            camera: None,
            is_streaming: false,
            current_index: 0,
            available_cameras,
            frame_rx: None,
        })
    }

    fn enumerate_cameras() -> Result<Vec<CameraInfo>> {
        // Use nokhwa's query function to get camera list
        let camera_infos = nokhwa::query(nokhwa::ApiBackend::Auto)?;
        
        let mut result = Vec::new();
        for (idx, info) in camera_infos.into_iter().enumerate() {
            let name = info.human_name().unwrap_or_else(|| format!("Camera {}", idx)).to_string();
            result.push(CameraInfo {
                index: idx,
                name,
            });
        }
        
        if result.is_empty() {
            anyhow::bail!("No cameras found");
        }
        
        Ok(result)
    }

    pub fn available_cameras(&self) -> &[CameraInfo] {
        &self.available_cameras
    }

    pub fn current_camera_index(&self) -> usize {
        self.current_index
    }

    pub fn is_streaming(&self) -> bool {
        self.is_streaming
    }

    pub fn try_get_frame(&mut self, timeout: Duration) -> Result<Option<RgbImage>> {
        if let Some(rx) = &self.frame_rx {
            match rx.recv_timeout(timeout) {
                Ok(frame) => return Ok(Some(frame)),
                Err(RecvTimeoutError::Timeout) => return Ok(None),
                Err(RecvTimeoutError::Disconnected) => {
                    self.frame_rx = None;
                    return Ok(None);
                }
            }
        }
        Ok(None)
    }

    pub fn start(&mut self, index: usize) -> Result<()> {
        self.stop();

        if index >= self.available_cameras.len() {
            anyhow::bail!("Camera index {} out of bounds", index);
        }

        let camera_index = CameraIndex::Index(index as u32);
        let requested = RequestedFormat::new(RequestedFormatType::AbsoluteHighestFrameRate);
        let mut camera = Camera::new(camera_index, requested)?;
        
        // Setup channel for frames
        let (tx, rx) = std::sync::mpsc::channel();
        self.frame_rx = Some(rx);
        
        // Set callback to receive frames - frames come as raw bytes
        camera.set_callback(move |result| {
            if let Ok(frame) = result {
                let buffer = frame.get_bytes();
                let width = frame.width() as usize;
                let height = frame.height() as usize;
                
                // Create RGB image from buffer
                let mut img_buf = RgbImage::new(width as u32, height as u32);
                for (i, pixel) in img_buf.pixels_mut().enumerate() {
                    let idx = i * 3;
                    if idx + 2 < buffer.len() {
                        *pixel = image::Rgb([buffer[idx], buffer[idx + 1], buffer[idx + 2]]);
                    }
                }
                
                let _ = tx.send(img_buf);
            }
        });
        
        camera.open_stream()?;

        self.camera = Some(camera);
        self.current_index = index;
        self.is_streaming = true;
        
        Ok(())
    }

    pub fn stop(&mut self) -> Result<()> {
        if let Some(mut camera) = self.camera.take() {
            let _ = camera.stop_stream();
        }
        self.frame_rx = None;
        self.is_streaming = false;
        Ok(())
    }

    pub fn toggle(&mut self) -> Result<()> {
        if self.is_streaming {
            self.stop()
        } else {
            self.start(self.current_index)
        }
    }

    pub fn set_camera(&mut self, index: usize) -> Result<()> {
        if index != self.current_index {
            self.start(index)?;
        }
        Ok(())
    }
}

impl Drop for CameraManager {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
