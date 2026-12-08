//! Showing the browser inside the app while the person drives it, instead of in a window of its
//! own. The browser window becomes a child of the main window, so the system moves, clips and
//! minimizes the two together. It keeps its label, so its pages still reach nothing of the app.
//! Windows only; elsewhere take over shows the browser window itself.

use serde::Deserialize;

/// Take over shows the browser inside the app.
pub const SUPPORTED: bool = cfg!(windows);

/// Where the app's panel wants the page, in physical pixels of the main window's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
// Only docking reads the fields.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// How round the panel's bottom corners are.
    #[serde(default)]
    pub radius: i32,
}

#[cfg(windows)]
pub use self::windows_dock::Dock;

#[cfg(not(windows))]
pub use self::no_dock::Dock;

/// Every method runs its work on the main thread, which owns the windows, in the order called.
#[cfg(windows)]
mod windows_dock {
    use std::sync::{Arc, Mutex, MutexGuard};

    use tauri::{AppHandle, Manager, PhysicalSize, Webview, WebviewWindow};
    use windows::Win32::{
        Foundation::HWND,
        Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn},
        UI::WindowsAndMessaging::{
            GWL_STYLE, GetWindowLongPtrW, HWND_TOP, SWP_FRAMECHANGED, SWP_SHOWWINDOW, SetParent, SetWindowLongPtrW,
            SetWindowPos, WS_CAPTION, WS_CHILD, WS_POPUP, WS_THICKFRAME, WS_VISIBLE,
        },
    };

    use super::Area;

    struct Docked {
        label: String,
        area: Area,
        /// The window as it was, to give back.
        style: isize,
        size: PhysicalSize<u32>,
    }

    #[derive(Default, Clone)]
    pub struct Dock(Arc<Mutex<Option<Docked>>>);

    impl Dock {
        fn docked(&self) -> MutexGuard<'_, Option<Docked>> {
            self.0.lock().unwrap_or_else(|e| e.into_inner())
        }

        /// Show the window `label` at `area`, or move it there. `wanted` is asked on the main
        /// thread, so a hand back that came first wins.
        pub fn place(&self, app: &AppHandle, label: String, area: Area, wanted: impl FnOnce() -> bool + Send + 'static) {
            let (dock, handle) = (self.clone(), app.clone());
            let queued = app.run_on_main_thread(move || {
                if wanted()
                    && let Err(e) = dock.place_now(&handle, label, area)
                {
                    tracing::warn!("could not show the browser inside the app: {e}");
                }
            });
            if let Err(e) = queued {
                tracing::warn!("could not show the browser inside the app: {e}");
            }
        }

        /// The area the docked window is in, if it is `label`.
        pub fn area_of(&self, label: &str) -> Option<Area> {
            self.docked().as_ref().filter(|docked| docked.label == label).map(|docked| docked.area)
        }

        /// Take the window out of the app and hide it. `None` takes out whichever is in.
        pub fn release(&self, app: &AppHandle, label: Option<String>) {
            let (dock, handle) = (self.clone(), app.clone());
            let _ = app.run_on_main_thread(move || dock.release_now(&handle, label.as_deref()));
        }

        /// The main window moved. The webview places its popups (lists, autofill) on screen, and
        /// a child window is not told that its parent moved.
        pub fn moved(&self, app: &AppHandle) {
            let label = self.docked().as_ref().map(|docked| docked.label.clone());
            if let Some(window) = label.and_then(|label| app.get_webview_window(&label)) {
                notify_moved(&window);
            }
        }

        fn place_now(&self, app: &AppHandle, label: String, area: Area) -> tauri::Result<()> {
            let (Some(main), Some(window)) = (app.get_webview_window("main"), app.get_webview_window(&label)) else {
                return Ok(());
            };
            let attached = self.docked().as_ref().is_some_and(|docked| docked.label == label);
            if !attached {
                self.release_now(app, None);
                let size = window.inner_size()?;
                window.set_decorations(false)?;
                let _ = window.set_shadow(false);
                let handle = hwnd(&window)?;
                // SAFETY: both windows are alive and owned by this, the main, thread.
                let style = unsafe { GetWindowLongPtrW(handle, GWL_STYLE) };
                let child = (style & !((WS_POPUP.0 | WS_CAPTION.0 | WS_THICKFRAME.0) as isize)) | WS_CHILD.0 as isize;
                unsafe {
                    SetWindowLongPtrW(handle, GWL_STYLE, child);
                    SetParent(handle, Some(hwnd(&main)?)).map_err(failed)?;
                }
                *self.docked() = Some(Docked { label, area, style, size });
                window.show()?;
                // Showing rewrites the style from Tauri's own idea of the window.
                // SAFETY: as above.
                unsafe { SetWindowLongPtrW(handle, GWL_STYLE, child | WS_VISIBLE.0 as isize) };
            } else if let Some(docked) = self.docked().as_mut() {
                docked.area = area;
            }
            // SAFETY: as above.
            unsafe {
                SetWindowPos(
                    hwnd(&window)?,
                    Some(HWND_TOP),
                    area.x,
                    area.y,
                    area.width.max(1),
                    area.height.max(1),
                    SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                )
                .map_err(failed)?;
            }
            round_bottom(hwnd(&window)?, area);
            if !attached {
                let webview: &Webview = window.as_ref();
                webview.set_focus()?;
                notify_moved(&window);
            }
            Ok(())
        }

        fn release_now(&self, app: &AppHandle, label: Option<&str>) {
            let docked = {
                let mut current = self.docked();
                match current.as_ref() {
                    Some(docked) if label.is_none_or(|label| label == docked.label) => current.take(),
                    _ => None,
                }
            };
            let Some(docked) = docked else { return };
            let Some(window) = app.get_webview_window(&docked.label) else { return };
            let _ = window.hide();
            if let Ok(handle) = hwnd(&window) {
                // SAFETY: the window is alive and owned by this, the main, thread.
                unsafe {
                    SetWindowRgn(handle, None, false);
                    let _ = SetParent(handle, None);
                    SetWindowLongPtrW(handle, GWL_STYLE, docked.style & !(WS_VISIBLE.0 as isize));
                }
            }
            let _ = window.set_decorations(true);
            // The agent gets the page back at the size it had.
            let _ = window.set_size(docked.size);
        }
    }

    /// A window is a rectangle, so it would paint over the panel's rounded corners: clip it.
    fn round_bottom(handle: HWND, area: Area) {
        let across = area.radius.max(0) * 2;
        // SAFETY: the window is alive; the system owns the region once it is set.
        unsafe {
            // Reaching above the window leaves the top corners square.
            let region = (across > 0)
                .then(|| CreateRoundRectRgn(0, -across, area.width + 1, area.height + 1, across, across));
            SetWindowRgn(handle, region, true);
        }
    }

    fn hwnd(window: &WebviewWindow) -> tauri::Result<HWND> {
        // Tauri's `HWND` is from another version of the `windows` crate.
        Ok(HWND(window.hwnd()?.0))
    }

    fn failed(e: windows::core::Error) -> tauri::Error {
        tauri::Error::Io(std::io::Error::other(e.to_string()))
    }

    fn notify_moved(window: &WebviewWindow) {
        let _ = window.with_webview(|platform| {
            // SAFETY: called on the webview's own thread, with a controller it owns.
            let _ = unsafe { platform.controller().NotifyParentWindowPositionChanged() };
        });
    }
}

/// Where the browser cannot be shown inside the app, nothing is ever docked.
#[cfg(not(windows))]
mod no_dock {
    use tauri::AppHandle;

    use super::Area;

    #[derive(Default, Clone)]
    pub struct Dock;

    impl Dock {
        pub fn place(&self, _: &AppHandle, _: String, _: Area, _: impl FnOnce() -> bool + Send + 'static) {}

        pub fn area_of(&self, _: &str) -> Option<Area> {
            None
        }

        pub fn release(&self, _: &AppHandle, _: Option<String>) {}

        pub fn moved(&self, _: &AppHandle) {}
    }
}
