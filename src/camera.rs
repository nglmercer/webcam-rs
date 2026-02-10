use anyhow::Result;
use nokhwa::CallbackCamera;
use nokhwa::utils::{CameraIndex, RequestedFormat, RequestedFormatType};
use nokhwa::pixel_format::RgbFormat;
use nokhwa::buffer::Buffer;
use std::sync::mpsc::{RecvTimeoutError};
use std::time::Duration;
use image::{RgbImage, ImageBuffer};

#[derive(Debug, Clone)]
pub struct CameraInfo {
    #[allow(dead_code)]
    pub index: usize,
    pub name: String,
}

pub struct CameraManager {
    camera: Option<CallbackCamera>,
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
        let camera_infos = nokhwa::query(nokhwa::utils::ApiBackend::Auto)?;
        
        let mut result = Vec::new();
        for (idx, info) in camera_infos.into_iter().enumerate() {
            let name = info.human_name();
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
        let _ = self.stop();

        if index >= self.available_cameras.len() {
            anyhow::bail!("Camera index {} out of bounds", index);
        }

        let camera_index = CameraIndex::Index(index as u32);
        let requested = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate);
        
        let (tx, rx) = std::sync::mpsc::channel();
        self.frame_rx = Some(rx);
        
        let mut camera = CallbackCamera::new(
            camera_index,
            requested,
            move |frame: Buffer| {
                // Use decode_image to properly convert the frame to RGB format
                match frame.decode_image::<RgbFormat>() {
                    Ok(decoded) => {
                        let res = frame.resolution();
                        let width = res.width_x as u32;
                        let height = res.height_y as u32;
                        
                        // Convert the decoded buffer to RgbImage
                        // decoded is an ImageBuffer, get the raw bytes
                        let raw_bytes: &[u8] = &decoded;
                        let img_buf: RgbImage = ImageBuffer::from_raw(
                            width,
                            height,
                            raw_bytes.to_vec(),
                        ).unwrap_or_else(|| {
                            RgbImage::new(width, height)
                        });
                        
                        let _ = tx.send(img_buf);
                    }
                    Err(e) => {
                        eprintln!("Error decoding frame: {:?}", e);
                    }
                }
            },
        )?;
        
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
