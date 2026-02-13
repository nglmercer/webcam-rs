use log::{debug, error, warn};
use minifb::Window;
use std::ptr;
use std::ffi::CString;

#[cfg(target_os = "linux")]
use x11::xlib::{
    self,
    XCloseDisplay, XDefaultScreen, XDisplayHeight, XDisplayWidth,
    XInternAtom, XOpenDisplay, XRootWindow, XSendEvent,
};

use crate::ui::events::WindowPosition;
use crate::config::WindowSize;

pub struct WindowManager {
    last_position: Option<(i32, i32)>,
}

impl WindowManager {
    pub fn new() -> Self {
        Self {
            last_position: None,
        }
    }

    /// Get the last known position of the window
    pub fn get_last_position(&self) -> Option<(i32, i32)> {
        self.last_position
    }

    /// Set window position to specific coordinates
    pub fn set_position_coords(&mut self, window: &Window, x: i32, y: i32) {
        debug!("Moving window to coordinates ({}, {})", x, y);

        #[cfg(target_os = "linux")]
        Self::x11_move_window(window, x, y);

        #[cfg(not(target_os = "linux"))]
        window.set_position(x as isize, y as isize);

        self.last_position = Some((x, y));
    }

    // ─── Screen Size ─────────────────────────────────────────────────

    #[cfg(target_os = "linux")]
    fn get_screen_size() -> Option<(i32, i32)> {
        unsafe {
            let display = XOpenDisplay(ptr::null());
            if display.is_null() {
                error!("Failed to open X display");
                return None;
            }
            let screen_num = XDefaultScreen(display);
            let width = XDisplayWidth(display, screen_num);
            let height = XDisplayHeight(display, screen_num);
            XCloseDisplay(display);
            Some((width, height))
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn get_screen_size() -> Option<(i32, i32)> {
        warn!("Screen size detection not implemented for this OS");
        None
    }

    // ─── Helpers: X11 display + window handle ────────────────────────

    /// Open an X11 display connection and get the xlib Window handle.
    /// Returns None (with error logged) if either fails.
    #[cfg(target_os = "linux")]
    unsafe fn x11_open(window: &Window) -> Option<(*mut xlib::Display, xlib::Window)> {
        let display = XOpenDisplay(ptr::null());
        if display.is_null() {
            error!("Failed to open X display");
            return None;
        }

        let xwindow = window.get_window_handle() as xlib::Window;
        if xwindow == 0 {
            error!("Got null window handle from minifb");
            XCloseDisplay(display);
            return None;
        }

        Some((display, xwindow))
    }

    // ─── set_position ────────────────────────────────────────────────

    pub fn set_position(&mut self, window: &mut Window, position: WindowPosition) {
        let (screen_w, screen_h) = match Self::get_screen_size() {
            Some(size) => size,
            None => return,
        };

        let (win_w_usize, win_h_usize) = window.get_size();
        let win_w = win_w_usize as i32;
        let win_h = win_h_usize as i32;

        let (x, y) = match position {
            WindowPosition::Top => ((screen_w - win_w) / 2, 0),
            WindowPosition::Bottom => ((screen_w - win_w) / 2, screen_h - win_h),
            WindowPosition::Left => (0, (screen_h - win_h) / 2),
            WindowPosition::Right => (screen_w - win_w, (screen_h - win_h) / 2),
            WindowPosition::TopLeft => (0, 0),
            WindowPosition::TopRight => (screen_w - win_w, 0),
            WindowPosition::BottomLeft => (0, screen_h - win_h),
            WindowPosition::BottomRight => (screen_w - win_w, screen_h - win_h),
        };

        debug!("Moving window to {:?} -> ({}, {})", position, x, y);

        #[cfg(target_os = "linux")]
        Self::x11_move_window(window, x, y);

        #[cfg(not(target_os = "linux"))]
        window.set_position(x as isize, y as isize);

        self.last_position = Some((x, y));
    }

    /// Move window via _NET_MOVERESIZE_WINDOW + XMoveWindow fallback.
    #[cfg(target_os = "linux")]
    fn x11_move_window(window: &Window, x: i32, y: i32) {
        unsafe {
            let (display, xwindow) = match Self::x11_open(window) {
                Some(v) => v,
                None => return,
            };

            let screen = XDefaultScreen(display);
            let root = XRootWindow(display, screen);

            let atom_name = CString::new("_NET_MOVERESIZE_WINDOW").unwrap();
            let net_moveresize = XInternAtom(display, atom_name.as_ptr(), 0);

            if net_moveresize != 0 {
                // source=2(pager), x_set(bit 8), y_set(bit 9), gravity=StaticGravity(10)
                let flags: i64 = (2 << 12) | (1 << 8) | (1 << 9) | 10;

                let mut event: xlib::XEvent = std::mem::zeroed();
                let mut msg: xlib::XClientMessageEvent = std::mem::zeroed();
                msg.type_ = xlib::ClientMessage;
                msg.window = xwindow;
                msg.message_type = net_moveresize;
                msg.format = 32;
                msg.data.set_long(0, flags);
                msg.data.set_long(1, x as i64);
                msg.data.set_long(2, y as i64);
                msg.data.set_long(3, 0);
                msg.data.set_long(4, 0);
                event.client_message = msg;

                let mask = (xlib::SubstructureRedirectMask | xlib::SubstructureNotifyMask) as i64;
                let result = XSendEvent(display, root, 0, mask, &mut event);

                if result != 0 {
                    debug!("Sent _NET_MOVERESIZE_WINDOW to ({}, {}) for 0x{:x}", x, y, xwindow);
                } else {
                    warn!("_NET_MOVERESIZE_WINDOW XSendEvent failed");
                }
            }

            xlib::XMoveWindow(display, xwindow, x, y);
            xlib::XFlush(display);
            XCloseDisplay(display);
        }
    }

    // ─── set_size ────────────────────────────────────────────────────

    pub fn set_size(&self, window: &Window, size: WindowSize) {
        let (width, height) = size.dimensions();
        if width == 0 || height == 0 {
            // Fullscreen → use screen dimensions
            if let Some((sw, sh)) = Self::get_screen_size() {
                self.set_size_pixels(window, sw as u32, sh as u32);
            }
            return;
        }
        self.set_size_pixels(window, width, height);
    }

    pub fn set_size_pixels(&self, window: &Window, width: u32, height: u32) {
        debug!("Resizing window to {}x{}", width, height);

        #[cfg(target_os = "linux")]
        Self::x11_resize_window(window, width, height);

        #[cfg(not(target_os = "linux"))]
        {
            let _ = (window, width, height);
            warn!("Programmatic resize not implemented for this OS");
        }
    }

    /// Resize via _NET_MOVERESIZE_WINDOW (width+height flags) + XResizeWindow fallback.
    #[cfg(target_os = "linux")]
    fn x11_resize_window(window: &Window, width: u32, height: u32) {
        unsafe {
            let (display, xwindow) = match Self::x11_open(window) {
                Some(v) => v,
                None => return,
            };

            let screen = XDefaultScreen(display);
            let root = XRootWindow(display, screen);

            let atom_name = CString::new("_NET_MOVERESIZE_WINDOW").unwrap();
            let net_moveresize = XInternAtom(display, atom_name.as_ptr(), 0);

            if net_moveresize != 0 {
                // source=2(pager), width_set(bit 10), height_set(bit 11), gravity=StaticGravity(10)
                // x/y NOT set (bits 8,9 = 0) — position unchanged
                let flags: i64 = (2 << 12) | (1 << 10) | (1 << 11) | 10;

                let mut event: xlib::XEvent = std::mem::zeroed();
                let mut msg: xlib::XClientMessageEvent = std::mem::zeroed();
                msg.type_ = xlib::ClientMessage;
                msg.window = xwindow;
                msg.message_type = net_moveresize;
                msg.format = 32;
                msg.data.set_long(0, flags);
                msg.data.set_long(1, 0); // x (not changed)
                msg.data.set_long(2, 0); // y (not changed)
                msg.data.set_long(3, width as i64);
                msg.data.set_long(4, height as i64);
                event.client_message = msg;

                let mask = (xlib::SubstructureRedirectMask | xlib::SubstructureNotifyMask) as i64;
                let result = XSendEvent(display, root, 0, mask, &mut event);

                if result != 0 {
                    debug!("Sent _NET_MOVERESIZE_WINDOW resize to {}x{} for 0x{:x}", width, height, xwindow);
                } else {
                    warn!("_NET_MOVERESIZE_WINDOW resize XSendEvent failed");
                }
            }

            xlib::XResizeWindow(display, xwindow, width, height);
            xlib::XFlush(display);
            XCloseDisplay(display);
        }
    }

    // ─── set_always_on_top ───────────────────────────────────────────

    pub fn set_always_on_top(&self, window: &mut Window, enabled: bool) {
        window.topmost(enabled);

        #[cfg(target_os = "linux")]
        Self::x11_set_always_on_top(window, enabled);

        debug!("Set always on top to {}", enabled);
    }

    /// Toggle _NET_WM_STATE_ABOVE via client message.
    #[cfg(target_os = "linux")]
    fn x11_set_always_on_top(window: &Window, enabled: bool) {
        unsafe {
            let (display, xwindow) = match Self::x11_open(window) {
                Some(v) => v,
                None => return,
            };

            let screen = XDefaultScreen(display);
            let root = XRootWindow(display, screen);

            let net_wm_state_name = CString::new("_NET_WM_STATE").unwrap();
            let net_wm_state_above_name = CString::new("_NET_WM_STATE_ABOVE").unwrap();

            let net_wm_state = XInternAtom(display, net_wm_state_name.as_ptr(), 0);
            let net_wm_state_above = XInternAtom(display, net_wm_state_above_name.as_ptr(), 0);

            if net_wm_state == 0 || net_wm_state_above == 0 {
                warn!("Failed to intern _NET_WM_STATE atoms");
                XCloseDisplay(display);
                return;
            }

            let action: i64 = if enabled { 1 } else { 0 };

            let mut event: xlib::XEvent = std::mem::zeroed();
            let mut msg: xlib::XClientMessageEvent = std::mem::zeroed();
            msg.type_ = xlib::ClientMessage;
            msg.window = xwindow;
            msg.message_type = net_wm_state;
            msg.format = 32;
            msg.data.set_long(0, action);
            msg.data.set_long(1, net_wm_state_above as i64);
            msg.data.set_long(2, 0);
            msg.data.set_long(3, 1);
            msg.data.set_long(4, 0);
            event.client_message = msg;

            let mask = (xlib::SubstructureRedirectMask | xlib::SubstructureNotifyMask) as i64;
            let result = XSendEvent(display, root, 0, mask, &mut event);

            if result == 0 {
                warn!("XSendEvent for _NET_WM_STATE_ABOVE failed");
            } else {
                debug!(
                    "Sent _NET_WM_STATE_ABOVE {} to X11 window 0x{:x}",
                    if enabled { "add" } else { "remove" },
                    xwindow
                );
            }

            xlib::XFlush(display);
            XCloseDisplay(display);
        }
    }
}
