//! The island: a small window without a frame, on top of everything, showing the WebUI's
//! `/companion` page. It is exactly as large as what the page shows.

use std::sync::Mutex;

use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::{overlay, platform::Rect};
use crate::browser::guard::ISLAND;

/// Below the top of the screen.
const TOP: f64 = 10.0;
const WIDTH: f64 = 540.0;

/// Where the island was last put by us. Elsewhere, the person moved it, and it stays theirs
/// until it is summoned again.
#[derive(Default)]
pub struct Place(Mutex<Placed>);

#[derive(Default)]
struct Placed {
    at: Option<(i32, i32)>,
    by_person: bool,
    marks: Vec<Rect>,
}

impl Placed {
    fn is_theirs(&mut self, now: PhysicalPosition<i32>) -> bool {
        self.by_person |= self.at.is_some_and(|(x, y)| (now.x - x).abs() > 2 || (now.y - y).abs() > 2);
        self.by_person
    }
}

pub fn island(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(ISLAND)
}

/// Builds the window hidden, so that later it only has to be shown.
pub fn build(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(window) = island(app) {
        return Ok(window);
    }
    let dev_url = app.config().build.dev_url.as_ref().map(|u| u.to_string());
    let opener = app.clone();
    let window = WebviewWindowBuilder::new(app, ISLAND, WebviewUrl::App("companion".into()))
        .title("Vizier companion")
        .inner_size(WIDTH, 160.0)
        .decorations(false)
        .shadow(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .accept_first_mouse(true)
        .focused(false)
        .visible(false)
        .on_navigation(move |url| crate::desktop::navigation_allowed(url.as_str(), dev_url.as_deref()))
        .on_new_window(move |url, _| {
            use tauri_plugin_opener::OpenerExt;
            if matches!(url.scheme(), "http" | "https" | "mailto") {
                let _ = opener.opener().open_url(url.as_str(), None::<&str>);
            }
            tauri::webview::NewWindowResponse::Deny
        })
        .build()?;
    #[cfg(windows)]
    round_corners(&window);
    Ok(window)
}

#[cfg(windows)]
fn round_corners(window: &WebviewWindow) {
    use ::windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
    if let Ok(hwnd) = window.hwnd() {
        // Windows 10 has no rounded corners and answers with an error.
        let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND as *const _ as *const _, 4) };
    }
}

pub fn is_visible(app: &AppHandle) -> bool {
    island(app).is_some_and(|w| w.is_visible().unwrap_or(false))
}

/// Summoned by the person: on the monitor they are using, ready to type in.
pub fn summon(app: &AppHandle) -> tauri::Result<()> {
    let window = build(app)?;
    if !window.is_visible().unwrap_or(false) {
        let cursor = window.cursor_position().ok();
        let monitor = cursor
            .and_then(|at| window.available_monitors().ok()?.into_iter().find(|m| holds(m, at)))
            .or_else(|| window.primary_monitor().ok().flatten());
        if let Some(monitor) = monitor {
            let place = app.state::<Place>();
            let mut placed = place.0.lock().unwrap_or_else(|e| e.into_inner());
            *placed = Placed::default();
            settle(&window, &monitor, &mut placed)?;
        }
    }
    window.show()?;
    window.set_focus()
}

fn holds(monitor: &tauri::Monitor, at: PhysicalPosition<f64>) -> bool {
    let (from, size) = (monitor.position(), monitor.size());
    let (x, y) = (at.x as i32 - from.x, at.y as i32 - from.y);
    x >= 0 && y >= 0 && x < size.width as i32 && y < size.height as i32
}

/// Comes back by itself. It never takes the keyboard from what the person is typing in.
pub fn show_quietly(app: &AppHandle) -> tauri::Result<()> {
    let window = build(app)?;
    if window.is_visible().unwrap_or(false) {
        return Ok(());
    }
    #[cfg(windows)]
    super::platform::windows::show_quietly(window.hwnd()?.0 as isize);
    #[cfg(target_os = "macos")]
    {
        let shown = window.clone();
        window.run_on_main_thread(move || {
            if let Ok(ns) = shown.ns_window() {
                super::platform::macos::show_quietly(ns);
            }
        })?;
    }
    // Linux has no way through the window toolkit; the window manager decides about the keyboard.
    #[cfg(target_os = "linux")]
    window.show()?;
    Ok(())
}

pub fn hide(app: &AppHandle) {
    if let Some(window) = island(app) {
        let _ = window.hide();
    }
}

/// The page measured itself. The island keeps its middle where it is.
pub fn resize(app: &AppHandle, width: f64, height: f64) -> tauri::Result<()> {
    let Some(window) = island(app) else { return Ok(()) };
    let Some(monitor) = window.current_monitor()?.or(window.primary_monitor()?) else { return Ok(()) };
    let room = monitor.work_area().size.to_logical::<f64>(monitor.scale_factor());
    let size = LogicalSize::new(width.clamp(200.0, room.width - 16.0), height.clamp(40.0, room.height - 2.0 * TOP));
    let place = app.state::<Place>();
    let mut placed = place.0.lock().unwrap_or_else(|e| e.into_inner());
    let (before, at) = (window.outer_size()?, window.outer_position()?);
    let theirs = placed.is_theirs(at);
    window.set_size(size)?;
    if theirs {
        let now = size.to_physical::<i32>(monitor.scale_factor());
        return window.set_position(PhysicalPosition::new(at.x + (before.width as i32 - now.width) / 2, at.y));
    }
    settle_sized(&window, &monitor, &mut placed, size.to_physical(monitor.scale_factor()))
}

/// Marks were drawn or have gone: the island makes room, unless the person has put it somewhere.
pub fn keep_clear(app: &AppHandle, marks: Vec<Rect>) -> tauri::Result<()> {
    let Some(window) = island(app) else { return Ok(()) };
    let place = app.state::<Place>();
    let mut placed = place.0.lock().unwrap_or_else(|e| e.into_inner());
    if placed.marks == marks {
        return Ok(());
    }
    placed.marks = marks;
    let at = window.outer_position()?;
    if placed.at.is_none() || placed.is_theirs(at) {
        return Ok(());
    }
    let Some(monitor) = window.current_monitor()? else { return Ok(()) };
    settle(&window, &monitor, &mut placed)
}

fn settle(window: &WebviewWindow, monitor: &tauri::Monitor, placed: &mut Placed) -> tauri::Result<()> {
    let size = window.outer_size()?;
    // From a monitor with another scale the size is still that one's.
    let now = window.scale_factor().unwrap_or(1.0);
    let size = size.to_logical::<f64>(now).to_physical(monitor.scale_factor());
    settle_sized(window, monitor, placed, size)
}

fn settle_sized(window: &WebviewWindow, monitor: &tauri::Monitor, placed: &mut Placed, size: PhysicalSize<u32>) -> tauri::Result<()> {
    let area = monitor.work_area();
    let screen = Rect::new(area.position.x, area.position.y, area.size.width as i32, area.size.height as i32);
    let scale = monitor.scale_factor();
    let top = (TOP * scale) as i32;
    let marks: Vec<Rect> = placed.marks.iter().map(|m| in_pixels(*m, scale)).collect();
    let x = overlay::island_x(screen, (size.width as i32, size.height as i32), top, &marks);
    let at = (x, screen.y + top);
    window.set_position(PhysicalPosition::new(at.0, at.1))?;
    placed.at = Some(at);
    Ok(())
}

/// macOS places controls in points, the other systems in pixels.
fn in_pixels(rect: Rect, scale: f64) -> Rect {
    if cfg!(target_os = "macos") {
        let by = |v: i32| (f64::from(v) * scale) as i32;
        return Rect::new(by(rect.x), by(rect.y), by(rect.w), by(rect.h));
    }
    rect
}

/// The middle of the island, in the units the system places controls in.
pub fn middle(app: &AppHandle) -> Option<(i32, i32)> {
    let window = island(app)?;
    let (at, size) = (window.outer_position().ok()?, window.outer_size().ok()?);
    let scale = if cfg!(target_os = "macos") { window.scale_factor().ok()? } else { 1.0 };
    let by = |v: i32| (f64::from(v) / scale) as i32;
    Some((by(at.x + size.width as i32 / 2), by(at.y + size.height as i32 / 2)))
}
