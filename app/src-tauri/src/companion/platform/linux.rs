//! Which kind of Linux desktop this is.

use std::sync::Arc;

use super::Desktop;

pub fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

pub fn desktop() -> Arc<dyn Desktop> {
    if is_wayland() { Arc::new(super::wayland::WaylandDesktop::new()) } else { Arc::new(super::x11::X11Desktop::new()) }
}
