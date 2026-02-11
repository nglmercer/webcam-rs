use anyhow::Result;
use image::{ImageBuffer, RgbImage};
use log::{debug, error, info, warn};
use nokhwa::buffer::Buffer;
use nokhwa::pixel_format::RgbFormat;
use nokhwa::utils::{CameraIndex, RequestedFormat, RequestedFormatType};
use nokhwa::CallbackCamera;
use std::sync::mpsc::{self, RecvTimeoutError, TryRecvError};
use std::time::Duration;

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
    frame_rx: Option<mpsc::Receiver<RgbImage>>,
    #[allow(dead_code)]
    frame_rate: u32,
    #[allow(dead_code)]
    resolution: (u32, u32),
}

impl CameraManager {
    #[allow(dead_code)]
    pub fn new() -> Result<Self> {
        let available_cameras = Self::enumerate_cameras()?;

        Ok(Self {
            camera: None,
            is_streaming: false,
            current_index: 0,
            available_cameras,
            frame_rx: None,
            frame_rate: 30,
            resolution: (640, 480),
        })
    }

    pub fn with_settings(frame_rate: u32, resolution: (u32, u32)) -> Result<Self> {
        let available_cameras = Self::enumerate_cameras()?;

        Ok(Self {
            camera: None,
            is_streaming: false,
            current_index: 0,
            available_cameras,
            frame_rx: None,
            frame_rate,
            resolution,
        })
    }

    fn enumerate_cameras() -> Result<Vec<CameraInfo>> {
        debug!("Enumerating available cameras...");
        let camera_infos = match nokhwa::query(nokhwa::utils::ApiBackend::Auto) {
            Ok(infos) => {
                info!("Found {} camera(s) from nokhwa query", infos.len());
                infos
            }
            Err(e) => {
                error!("Failed to query cameras: {:?}", e);
                anyhow::bail!("Failed to query cameras: {:?}", e);
            }
        };

        let mut result = Vec::new();
        for (idx, info) in camera_infos.into_iter().enumerate() {
            let name = info.human_name();
            debug!("Camera {}: name='{}'", idx, name);
            result.push(CameraInfo { index: idx, name });
        }

        if result.is_empty() {
            error!("No cameras found after enumeration");
            anyhow::bail!("No cameras found");
        }

        info!("Successfully enumerated {} cameras", result.len());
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

    #[allow(dead_code)]
    pub fn set_frame_rate(&mut self, fps: u32) {
        self.frame_rate = fps;
    }

    #[allow(dead_code)]
    pub fn set_resolution(&mut self, width: u32, height: u32) {
        self.resolution = (width, height);
    }

    /// Get the latest frame, discarding any buffered frames to avoid desynchronization
    /// Returns None if timeout occurs or channel is disconnected
    pub fn try_get_frame(&mut self, timeout: Duration) -> Result<Option<RgbImage>> {
        //debug!("try_get_frame called (timeout: {:?})", timeout);
        if let Some(rx) = &self.frame_rx {
            // First, try to get the initial frame with timeout
            let initial_frame = match rx.recv_timeout(timeout) {
                Ok(frame) => {
                    //debug!("Received frame ({}x{})", frame.width(), frame.height());
                    Some(frame)
                }
                Err(RecvTimeoutError::Timeout) => {
                    debug!("Frame receive timeout");
                    return Ok(None);
                }
                Err(RecvTimeoutError::Disconnected) => {
                    warn!("Frame channel disconnected");
                    self.frame_rx = None;
                    return Ok(None);
                }
            };

            // Now drain any additional frames that have accumulated, keeping only the latest
            let mut latest_frame = initial_frame;
            let mut drained_count = 0;
            loop {
                match rx.try_recv() {
                    Ok(frame) => {
                        latest_frame = Some(frame);
                        drained_count += 1;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        warn!("Frame channel disconnected during drain");
                        self.frame_rx = None;
                        break;
                    }
                }
            }
            if drained_count > 0 {
            //    debug!("Drained {} buffered frames", drained_count);
            }

            Ok(latest_frame)
        } else {
            debug!("No frame receiver available (camera not streaming?)");
            Ok(None)
        }
    }

    pub fn start(&mut self, index: usize) -> Result<()> {
        debug!("Starting camera at index {}", index);
        let _ = self.stop();

        if index >= self.available_cameras.len() {
            error!(
                "Camera index {} out of bounds (max: {})",
                index,
                self.available_cameras.len()
            );
            anyhow::bail!("Camera index {} out of bounds", index);
        }

        let camera_index = CameraIndex::Index(index as u32);
        info!(
            "Starting camera '{}' (index: {}, frame_rate: {}, resolution: {}x{})",
            self.available_cameras[index].name,
            index,
            self.frame_rate,
            self.resolution.0,
            self.resolution.1
        );

        // Use AbsoluteHighestFrameRate for best performance
        let requested =
            RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate);
        debug!("Requested format: {:?}", requested);

        // Use bounded channel with small capacity to prevent frame accumulation
        let (tx, rx) = mpsc::sync_channel(2);
        self.frame_rx = Some(rx);
        debug!("Created frame channel with capacity 2");

        let mut camera = CallbackCamera::new(camera_index, requested, move |frame: Buffer| {
            // Use decode_image to properly convert the frame to RGB format
            match frame.decode_image::<RgbFormat>() {
                Ok(decoded) => {
                    let res = frame.resolution();
                    let width = res.width_x;
                    let height = res.height_y;

                    // Convert the decoded buffer to RgbImage
                    // decoded is an ImageBuffer, get the raw bytes
                    let raw_bytes: &[u8] = &decoded;
                    let img_buf: RgbImage =
                        ImageBuffer::from_raw(width, height, raw_bytes.to_vec())
                            .unwrap_or_else(|| RgbImage::new(width, height));

                    // Use try_send to avoid blocking if buffer is full
                    // This helps drop old frames if consumer is slow
                    let _ = tx.try_send(img_buf);
                }
                Err(e) => {
                    warn!("Error decoding frame from camera: {:?}", e);
                }
            }
        })?;

        debug!("CallbackCamera created, opening stream...");
        camera.open_stream()?;
        info!("Camera stream started successfully");

        self.camera = Some(camera);
        self.current_index = index;
        self.is_streaming = true;

        Ok(())
    }

    pub fn stop(&mut self) -> Result<()> {
        debug!("Stopping camera (current_index: {})", self.current_index);
        if let Some(mut camera) = self.camera.take() {
            debug!("Calling stop_stream on camera");
            let _ = camera.stop_stream();
            debug!("Camera stream stopped");
        } else {
            debug!("No active camera to stop");
        }
        self.frame_rx = None;
        self.is_streaming = false;
        info!("Camera stopped");
        Ok(())
    }

    pub fn toggle(&mut self) -> Result<()> {
        debug!(
            "Toggling camera (currently streaming: {})",
            self.is_streaming
        );
        if self.is_streaming {
            debug!("Stopping camera via toggle");
            self.stop()
        } else {
            debug!("Starting camera via toggle");
            self.start(self.current_index)
        }
    }

    pub fn set_camera(&mut self, index: usize) -> Result<()> {
        if index != self.current_index {
            info!(
                "Switching camera from index {} to {}",
                self.current_index, index
            );
            self.start(index)?;
        } else {
            debug!("Camera already at index {}, no change needed", index);
        }
        Ok(())
    }
}

impl Drop for CameraManager {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
