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

pub struct WindowManager {
    last_position: Option<(isize, isize)>,
}

impl WindowManager {
    pub fn new() -> Self {
        Self {
            last_position: None,
        }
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

    // ─── set_position ────────────────────────────────────────────────
    // On Wayland+XWayland (e.g. KDE Plasma), direct XMoveWindow calls
    // are often ignored by the compositor. We use _NET_MOVERESIZE_WINDOW
    // client message which requests the WM to move the window on our
    // behalf, plus a direct XMoveWindow as fallback.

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

        self.last_position = Some((x as isize, y as isize));
    }

    /// Move window using X11 — tries multiple approaches for maximum compatibility:
    /// 1. _NET_MOVERESIZE_WINDOW client message (asks WM politely — works on KWin/KDE Wayland)
    /// 2. Direct XMoveWindow (works on plain X11/i3/etc)
    /// 3. ConfigureRequest event (another WM-friendly approach)
    #[cfg(target_os = "linux")]
    fn x11_move_window(window: &Window, x: i32, y: i32) {
        unsafe {
            let display = XOpenDisplay(ptr::null());
            if display.is_null() {
                error!("Failed to open X display for move");
                return;
            }

            let xwindow = window.get_window_handle() as xlib::Window;
            if xwindow == 0 {
                error!("Got null window handle from minifb");
                XCloseDisplay(display);
                return;
            }

            let screen = XDefaultScreen(display);
            let root = XRootWindow(display, screen);

            // Approach 1: _NET_MOVERESIZE_WINDOW client message
            // This is the EWMH way to ask the window manager to move/resize a window.
            // KWin on Wayland respects this even for XWayland windows.
            //
            // data.l[0] = gravity_and_flags
            //   bits 8-11: source indication (2 = pager/direct user action)
            //   bit 8: x set, bit 9: y set, bit 10: width set, bit 11: height set
            //   bits 0-7: gravity (0 = use window gravity)
            // data.l[1] = x
            // data.l[2] = y
            // data.l[3] = width (unused)
            // data.l[4] = height (unused)
            let atom_name = CString::new("_NET_MOVERESIZE_WINDOW").unwrap();
            let net_moveresize = XInternAtom(display, atom_name.as_ptr(), 0);

            if net_moveresize != 0 {
                // Flags: gravity=StaticGravity(10), source=2(pager), x_set, y_set
                // Bits: source indication in bits 12-13 (value 2 = "pager" / direct action)
                // bit 8 = x present, bit 9 = y present
                // gravity in bits 0-7 = 10 (StaticGravity)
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
                msg.data.set_long(3, 0); // width (not changed)
                msg.data.set_long(4, 0); // height (not changed)
                event.client_message = msg;

                let mask = (xlib::SubstructureRedirectMask | xlib::SubstructureNotifyMask) as i64;
                let result = XSendEvent(display, root, 0, mask, &mut event);

                if result != 0 {
                    debug!("Sent _NET_MOVERESIZE_WINDOW to ({}, {}) for 0x{:x}", x, y, xwindow);
                } else {
                    warn!("_NET_MOVERESIZE_WINDOW XSendEvent failed");
                }
            }

            // Approach 2: Direct XMoveWindow as fallback
            // Works on traditional X11 WMs that don't intercept the client message
            xlib::XMoveWindow(display, xwindow, x, y);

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
    /// Works through XWayland since compositors like KWin forward EWMH hints.
    #[cfg(target_os = "linux")]
    fn x11_set_always_on_top(window: &Window, enabled: bool) {
        unsafe {
            let display = XOpenDisplay(ptr::null());
            if display.is_null() {
                error!("Failed to open X display for set_always_on_top");
                return;
            }

            let xwindow = window.get_window_handle() as xlib::Window;
            if xwindow == 0 {
                error!("Got null window handle from minifb");
                XCloseDisplay(display);
                return;
            }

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

            // action: 0 = remove, 1 = add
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
            msg.data.set_long(3, 1); // source: normal application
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
