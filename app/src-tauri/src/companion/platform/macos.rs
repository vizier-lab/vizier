//! macOS: the Accessibility interface to read and act, Quartz for pictures and for the borrowed
//! mouse and keyboard, and small panels for what is drawn over the screen. Positions are points,
//! which is what all three speak.

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    ptr::NonNull,
    sync::Mutex,
    time::{Duration, Instant},
};

use dispatch2::DispatchQueue;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSFont, NSImage, NSImageView, NSPanel, NSScreen, NSTextAlignment, NSTextField,
    NSWindowCollectionBehavior, NSWindowSharingType, NSWindowStyleMask, NSWorkspace,
};
use objc2_application_services::{
    AXCopyMultipleAttributeOptions, AXError, AXIsProcessTrusted, AXIsProcessTrustedWithOptions, AXUIElement, AXValue,
    AXValueType, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::*;
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSURL};

use super::{worker::Worker, *};

/// How long another program may take to answer one question.
const ANSWER: f32 = 5.0;

pub struct MacDesktop {
    reader: Worker<Reader>,
    screen: Mutex<(i32, i32)>,
}

impl Default for MacDesktop {
    fn default() -> Self {
        Self::new()
    }
}

impl MacDesktop {
    pub fn new() -> Self {
        Self { reader: Worker::new("companion-reader", Reader::default), screen: Mutex::new((0, 0)) }
    }

    fn read_with<T: Send + 'static>(&self, f: impl FnOnce(&mut Reader) -> Result<T> + Send + 'static) -> Result<T> {
        if !unsafe { AXIsProcessTrusted() } {
            return Err(Trouble::NotAllowed(NEEDS_ACCESS.into()));
        }
        self.reader.ask(f)?
    }

    fn display(&self) -> Rect {
        let (x, y) = *self.screen.lock().unwrap_or_else(|e| e.into_inner());
        let (mut id, mut count) = (0, 0);
        unsafe { CGGetDisplaysWithPoint(CGPoint::new(f64::from(x), f64::from(y)), 1, &mut id, &mut count) };
        rect(CGDisplayBounds(if count == 0 { CGMainDisplayID() } else { id }))
    }
}

const NEEDS_ACCESS: &str = "macOS lets Vizier read other programs only once Accessibility is switched on for it";
const NEEDS_RECORDING: &str = "macOS lets Vizier see windows only once Screen Recording is switched on for it";

fn rect(r: CGRect) -> Rect {
    Rect::new(r.origin.x as i32, r.origin.y as i32, r.size.width as i32, r.size.height as i32)
}

fn cg(r: Rect) -> CGRect {
    CGRect::new(CGPoint::new(f64::from(r.x), f64::from(r.y)), CGSize::new(f64::from(r.w), f64::from(r.h)))
}

// ---------------------------------------------------------------- windows

type Fields = CFDictionary<CFString, CFType>;

/// A window as the window server knows it.
#[derive(Debug, Clone)]
struct Shown {
    id: u32,
    pid: i32,
    title: String,
    app: String,
    bounds: Rect,
    layer: i32,
    on_screen: bool,
}

fn field(of: &Fields, name: &str) -> Option<CFRetained<CFType>> {
    of.get(&CFString::from_str(name))
}

fn number(of: &Fields, name: &str) -> Option<i64> {
    field(of, name)?.downcast_ref::<CFNumber>()?.as_i64().or_else(|| {
        let value = field(of, name)?;
        Some(value.downcast_ref::<CFNumber>()?.as_f64()? as i64)
    })
}

fn words(value: &CFType) -> Option<String> {
    value.downcast_ref::<CFString>().map(|s| s.to_string())
}

/// Front to back.
fn shown(all: bool) -> Vec<Shown> {
    let option = if all { CGWindowListOption::OptionAll } else { CGWindowListOption::OptionOnScreenOnly };
    let Some(list) = CGWindowListCopyWindowInfo(option, 0) else { return vec![] };
    let list: CFRetained<CFArray<Fields>> = unsafe { CFRetained::cast_unchecked(list) };
    list.iter()
        .filter_map(|w| {
            let bounds = field(&w, "kCGWindowBounds")?;
            let bounds: CFRetained<Fields> = unsafe { CFRetained::cast_unchecked(bounds) };
            let side = |name| number(&bounds, name).unwrap_or(0) as i32;
            Some(Shown {
                id: number(&w, "kCGWindowNumber")? as u32,
                pid: number(&w, "kCGWindowOwnerPID")? as i32,
                title: field(&w, "kCGWindowName").and_then(|t| words(&t)).unwrap_or_default(),
                app: field(&w, "kCGWindowOwnerName").and_then(|t| words(&t)).unwrap_or_default(),
                bounds: Rect::new(side("X"), side("Y"), side("Width"), side("Height")),
                layer: number(&w, "kCGWindowLayer").unwrap_or(0) as i32,
                on_screen: field(&w, "kCGWindowIsOnscreen")
                    .is_some_and(|v| v.downcast_ref::<CFBoolean>().is_some_and(|b| b.as_bool())),
            })
        })
        .collect()
}

fn own_pid() -> i32 {
    std::process::id() as i32
}

fn find(id: u64) -> Option<Shown> {
    shown(true).into_iter().find(|w| u64::from(w.id) == id)
}

impl Shown {
    fn describe(self) -> Window {
        // Without Screen Recording, macOS keeps the titles to itself.
        let title = if self.title.is_empty() { self.app.clone() } else { self.title };
        Window { handle: Handle::Window(u64::from(self.id)), title, app: self.app, visible: self.on_screen }
    }
}

/// The window under a point. Marks are ours and let clicks through, so they do not count.
fn on_top_at(x: i32, y: i32) -> Option<Shown> {
    shown(false).into_iter().find(|w| {
        w.bounds.contains(x, y) && !(w.pid == own_pid() && w.layer == MARK_LEVEL as i32) && w.layer < 1000
    })
}

/// The window itself, or a menu or sheet of the same program that lies over it.
fn belongs_to(top: &Shown, window: &Shown) -> bool {
    top.id == window.id || (top.pid == window.pid && top.layer > 0)
}

// ---------------------------------------------------------------- reading and acting

struct Element(CFRetained<AXUIElement>);

#[derive(Default)]
struct Reader {
    known: HashMap<u64, Element>,
    next: u64,
    woken: Vec<i32>,
}

const ROLE: usize = 0;
const SUBROLE: usize = 1;
const TITLE: usize = 2;
const DESCRIPTION: usize = 3;
const VALUE: usize = 4;
const ENABLED: usize = 5;
const FOCUSED: usize = 6;
const SELECTED: usize = 7;
const EXPANDED: usize = 8;
const DISCLOSING: usize = 9;
const POSITION: usize = 10;
const SIZE: usize = 11;
const CHILDREN: usize = 12;
const ATTRIBUTES: [&str; 13] = [
    "AXRole",
    "AXSubrole",
    "AXTitle",
    "AXDescription",
    "AXValue",
    "AXEnabled",
    "AXFocused",
    "AXSelected",
    "AXExpanded",
    "AXDisclosing",
    "AXPosition",
    "AXSize",
    "AXChildren",
];

fn trouble(e: AXError) -> Trouble {
    match e {
        AXError::InvalidUIElement => Trouble::Gone,
        AXError::ActionUnsupported | AXError::AttributeUnsupported | AXError::NotImplemented | AXError::IllegalArgument => {
            Trouble::CannotAct
        }
        AXError::APIDisabled => Trouble::NotAllowed(NEEDS_ACCESS.into()),
        AXError::CannotComplete => Trouble::Failed("the program did not answer".into()),
        other => Trouble::Failed(format!("the program refused ({})", other.0)),
    }
}

fn ok(e: AXError) -> Result<()> {
    if e == AXError::Success { Ok(()) } else { Err(trouble(e)) }
}

fn get(of: &AXUIElement, name: &str) -> Option<CFRetained<CFType>> {
    let mut value: *const CFType = std::ptr::null();
    let done = unsafe { of.copy_attribute_value(&CFString::from_str(name), NonNull::from(&mut value)) };
    let value = NonNull::new(value.cast_mut())?;
    (done == AXError::Success).then(|| unsafe { CFRetained::from_raw(value) })
}

fn get_element(of: &AXUIElement, name: &str) -> Option<CFRetained<AXUIElement>> {
    get(of, name)?.downcast::<AXUIElement>().ok()
}

fn get_elements(of: &AXUIElement, name: &str) -> Vec<CFRetained<AXUIElement>> {
    get(of, name).map(|v| elements(&v)).unwrap_or_default()
}

fn elements(value: &CFType) -> Vec<CFRetained<AXUIElement>> {
    let Some(list) = value.downcast_ref::<CFArray>() else { return vec![] };
    let list: &CFArray<CFType> = unsafe { list.cast_unchecked() };
    list.iter().filter_map(|e| e.downcast::<AXUIElement>().ok()).collect()
}

fn get_flag(of: &AXUIElement, name: &str) -> bool {
    get(of, name).is_some_and(|v| flag(&v) == Some(true))
}

fn flag(value: &CFType) -> Option<bool> {
    value.downcast_ref::<CFBoolean>().map(|b| b.as_bool())
}

fn set(of: &AXUIElement, name: &str, value: &CFType) -> Result<()> {
    ok(unsafe { of.set_attribute_value(&CFString::from_str(name), value) })
}

fn can_set(of: &AXUIElement, name: &str) -> bool {
    let mut can = 0u8;
    let asked = unsafe { of.is_attribute_settable(&CFString::from_str(name), NonNull::from(&mut can)) };
    asked == AXError::Success && can != 0
}

fn act(on: &AXUIElement, action: &str) -> Result<()> {
    let start = Instant::now();
    match unsafe { on.perform_action(&CFString::from_str(action)) } {
        // A button that opens a dialog may answer only once the dialog is closed.
        AXError::CannotComplete if start.elapsed().as_secs_f32() >= ANSWER * 0.9 => Ok(()),
        e => ok(e),
    }
}

fn actions(of: &AXUIElement) -> Vec<String> {
    let mut names: *const CFArray = std::ptr::null();
    let done = unsafe { of.copy_action_names(NonNull::from(&mut names)) };
    let Some(names) = NonNull::new(names.cast_mut()) else { return vec![] };
    let names: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(CFRetained::from_raw(names)) };
    if done == AXError::Success { names.iter().filter_map(|n| words(&n)).collect() } else { vec![] }
}

fn point(value: &CFType) -> Option<CGPoint> {
    let mut p = CGPoint::ZERO;
    let read = unsafe { value.downcast_ref::<AXValue>()?.value(AXValueType::CGPoint, NonNull::from(&mut p).cast()) };
    read.then_some(p)
}

fn size(value: &CFType) -> Option<CGSize> {
    let mut s = CGSize::ZERO;
    let read = unsafe { value.downcast_ref::<AXValue>()?.value(AXValueType::CGSize, NonNull::from(&mut s).cast()) };
    read.then_some(s)
}

fn bounds_of(element: &AXUIElement) -> Option<Rect> {
    let at = point(&*get(element, "AXPosition")?)?;
    let size = size(&*get(element, "AXSize")?)?;
    Some(rect(CGRect::new(at, size)))
}

/// All attributes of a control in one question; what it lacks is `None`.
fn attributes(of: &AXUIElement) -> Result<Vec<Option<CFRetained<CFType>>>> {
    let names: Vec<CFRetained<CFString>> = ATTRIBUTES.iter().map(|n| CFString::from_str(n)).collect();
    let names = CFArray::from_retained_objects(&names);
    let mut values: *const CFArray = std::ptr::null();
    ok(unsafe {
        of.copy_multiple_attribute_values(names.as_opaque(), AXCopyMultipleAttributeOptions(0), NonNull::from(&mut values))
    })?;
    let values = NonNull::new(values.cast_mut()).ok_or(Trouble::Gone)?;
    let values: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(CFRetained::from_raw(values)) };
    let is_error = |v: &CFType| v.downcast_ref::<AXValue>().is_some_and(|v| unsafe { v.r#type() } == AXValueType::AXError);
    let mut out: Vec<_> = values.iter().map(|v| (!is_error(&v)).then_some(v)).collect();
    out.resize_with(ATTRIBUTES.len(), || None);
    Ok(out)
}

fn role(of: &str) -> &'static str {
    match of {
        "AXButton" => "button",
        "AXCheckBox" => "checkbox",
        "AXPopUpButton" | "AXComboBox" => "combobox",
        "AXTextField" | "AXTextArea" => "edit",
        "AXLink" => "link",
        "AXImage" => "image",
        "AXList" => "list",
        "AXMenu" | "AXMenuBar" => "menu",
        "AXMenuItem" | "AXMenuBarItem" | "AXMenuButton" => "menuitem",
        "AXProgressIndicator" | "AXBusyIndicator" => "progress",
        "AXRadioButton" => "radio",
        "AXScrollBar" => "scrollbar",
        "AXSlider" => "slider",
        "AXIncrementor" => "spinner",
        "AXTabGroup" => "tabs",
        "AXStaticText" => "text",
        "AXHeading" => "header",
        "AXToolbar" => "toolbar",
        "AXOutline" => "tree",
        "AXRow" => "row",
        "AXCell" => "cell",
        "AXTable" => "table",
        "AXGroup" | "AXRadioGroup" => "group",
        "AXWebArea" => "document",
        "AXWindow" | "AXSheet" | "AXDrawer" => "window",
        "AXSplitter" => "separator",
        "AXScrollArea" | "AXSplitGroup" | "AXLayoutArea" => "pane",
        _ => "custom",
    }
}

impl Reader {
    fn keep(&mut self, element: &CFRetained<AXUIElement>) -> u64 {
        self.next += 1;
        self.known.insert(self.next, Element(element.clone()));
        self.next
    }

    fn element(&self, id: u64) -> Result<CFRetained<AXUIElement>> {
        self.known.get(&id).map(|e| e.0.clone()).ok_or(Trouble::Gone)
    }

    fn app(pid: i32) -> CFRetained<AXUIElement> {
        unsafe {
            let app = AXUIElement::new_application(pid);
            app.set_messaging_timeout(ANSWER);
            app
        }
    }

    /// The program's own handle of a window, found by where it is and what it is called.
    fn window(shown: &Shown) -> Result<CFRetained<AXUIElement>> {
        let near = |a: Rect, b: Rect| (a.x - b.x).abs() <= 2 && (a.y - b.y).abs() <= 2 && (a.w - b.w).abs() <= 2 && (a.h - b.h).abs() <= 2;
        let mut same: Vec<_> = get_elements(&Self::app(shown.pid), "AXWindows")
            .into_iter()
            .filter(|w| bounds_of(w).is_some_and(|b| near(b, shown.bounds)))
            .collect();
        if same.len() > 1 {
            same.retain(|w| get(w, "AXTitle").and_then(|t| words(&t)).unwrap_or_default() == shown.title);
        }
        // Two alike in every way: reading the wrong one is worse than reading none.
        match same.len() {
            1 => Ok(same.remove(0)),
            0 => Err(Trouble::Gone),
            _ => Err(Trouble::Failed("two windows of that program cannot be told apart; move one of them".into())),
        }
    }

    fn node(&mut self, element: &CFRetained<AXUIElement>, window: Handle, depth: u16, id: Option<u64>, area: Option<Rect>) -> Result<(Node, Vec<CFRetained<AXUIElement>>)> {
        let of = attributes(element)?;
        let text = |i: usize| of[i].as_deref().and_then(words).unwrap_or_default();
        let on = |i: usize| of[i].as_deref().and_then(flag);
        let (kind, sub) = (text(ROLE), text(SUBROLE));
        let role = role(&kind);
        let password = sub == "AXSecureTextField";
        let enabled = on(ENABLED) != Some(false);
        let toggles = matches!(role, "checkbox") || sub == "AXSwitch" || sub == "AXToggle";
        let selects = matches!(role, "radio" | "row" | "cell") || sub == "AXTabButton";
        let number = of[VALUE].as_deref().and_then(|v| v.downcast_ref::<CFNumber>()).and_then(|n| n.as_f64());

        let offers = if matches!(role, "group" | "pane" | "text" | "scrollbar" | "separator" | "window") && depth > 0 {
            vec![]
        } else {
            actions(element)
        };
        let offers = |name: &str| offers.iter().any(|a| a == name);
        let mut can = vec![];
        let mut states = vec![];
        if toggles {
            states.push(match number {
                Some(1.0) => "on",
                Some(2.0) => "partly on",
                _ => "off",
            });
        }
        if on(SELECTED) == Some(true) || (selects && role == "radio" && number == Some(1.0)) {
            states.push("selected");
        }
        let unfolds = on(EXPANDED).or_else(|| on(DISCLOSING));
        if let Some(open) = unfolds {
            states.push(if open { "expanded" } else { "collapsed" });
        }
        if enabled {
            if toggles && offers("AXPress") {
                can.push(Do::Toggle);
            } else if offers("AXPress") {
                can.push(Do::Press);
            }
            if matches!(role, "edit" | "slider" | "combobox") && !password && can_set(element, "AXValue") {
                can.push(Do::SetText);
            }
            if selects && (role == "radio" || can_set(element, "AXSelected")) {
                can.push(Do::Select);
            }
            let name = if of[EXPANDED].is_some() { "AXExpanded" } else { "AXDisclosing" };
            if unfolds.is_some() && can_set(element, name) {
                can.extend([Do::Expand, Do::Collapse]);
            }
        } else {
            states.push("disabled");
        }
        if on(FOCUSED) == Some(true) {
            states.push("focused");
        }
        let place = of[POSITION].as_deref().and_then(point).zip(of[SIZE].as_deref().and_then(size));
        let place = place.map(|(at, size)| rect(CGRect::new(at, size)));
        if let (Some(area), Some(place)) = (area, place)
            && geometry::subtract(area, place) == vec![area]
        {
            states.push(OFF_SCREEN);
            if offers("AXScrollToVisible") {
                can.push(Do::ScrollTo);
            }
        }
        let value = match of[VALUE].as_deref() {
            _ if password || toggles => None,
            Some(v) => words(v).or_else(|| number.map(|n| n.to_string())),
            None => None,
        };
        let title = text(TITLE);
        let mut name = if title.is_empty() { text(DESCRIPTION) } else { title };
        // Plain text is its own name, as on the other systems.
        let value = if role == "text" && name.is_empty() {
            name = value.unwrap_or_default();
            None
        } else {
            value
        };
        let children = of[CHILDREN].as_deref().map(elements).unwrap_or_default();
        let id = id.unwrap_or_else(|| self.keep(element));
        let control = Control { id, window, role: role.into(), name };
        Ok((Node { control, depth, value, states, actions: can, password }, children))
    }

    fn walk(&mut self, element: &CFRetained<AXUIElement>, at: (Handle, Rect), depth: u16, limit: usize, out: &mut Reading) -> Result<()> {
        if out.nodes.len() >= limit {
            out.truncated = true;
            return Ok(());
        }
        let (node, children) = self.node(element, at.0, depth, None, Some(at.1))?;
        out.nodes.push(node);
        if depth < 60 {
            for child in children {
                // One control that went away meanwhile is no reason to give up on the rest.
                let _ = self.walk(&child, at, depth + 1, limit, out);
            }
        }
        Ok(())
    }

    fn read(&mut self, shown: &Shown, within: Option<u64>, limit: usize) -> Result<Reading> {
        if self.known.len() > 60_000 {
            self.known.clear();
        }
        let at = (Handle::Window(u64::from(shown.id)), shown.bounds);
        let mut out = Reading { nodes: vec![], truncated: false };
        if let Some(id) = within {
            let element = self.element(id)?;
            self.walk(&element, at, 0, limit, &mut out)?;
            return Ok(out);
        }
        let window = Self::window(shown)?;
        self.walk(&window, at, 0, limit, &mut out)?;
        if out.nodes.len() < 40 && !self.woken.contains(&shown.pid) {
            // Electron and Chrome describe their pages only once asked to.
            self.woken.push(shown.pid);
            let app = Self::app(shown.pid);
            let yes = CFBoolean::new(true);
            if set(&app, "AXManualAccessibility", yes).is_ok() || set(&app, "AXEnhancedUserInterface", yes).is_ok() {
                std::thread::sleep(Duration::from_millis(900));
                out = Reading { nodes: vec![], truncated: false };
                self.walk(&window, at, 0, limit, &mut out)?;
            }
        }
        let app = Self::app(shown.pid);
        // Its open and save dialogs are windows of their own.
        for other in get_elements(&app, "AXWindows") {
            if other != window && get_flag(&other, "AXModal") {
                let _ = self.walk(&other, at, 1, limit, &mut out);
            }
        }
        // The menu bar works on the program's main window, so it goes only with that one.
        if get_flag(&window, "AXMain")
            && let Some(bar) = get_element(&app, "AXMenuBar")
        {
            for item in get_elements(&bar, "AXChildren").into_iter().skip(1) {
                if out.nodes.len() >= limit {
                    break;
                }
                let Ok((node, menus)) = self.node(&item, at.0, 1, None, None) else { continue };
                let open = node.states.contains(&"selected");
                out.nodes.push(node);
                if open {
                    for menu in menus {
                        let _ = self.walk(&menu, at, 2, limit, &mut out);
                    }
                }
            }
        }
        Ok(out)
    }

    fn act(&mut self, control: &Control, shown: &Shown, action: Do, text: Option<&str>) -> Result<()> {
        let element = self.element(control.id)?;
        if control.role == "menuitem" && get(&element, "AXMenuItemCmdChar").is_some() && !get_flag(&*Self::window(shown)?, "AXMain") {
            return Err(Trouble::WrongWindow);
        }
        match action {
            Do::Press | Do::Toggle => act(&element, "AXPress"),
            Do::SetText => {
                let text = text.unwrap_or_default();
                if get(&element, "AXValue").is_some_and(|v| v.downcast_ref::<CFNumber>().is_some()) {
                    let number = text.trim().parse::<f64>().map_err(|_| Trouble::Failed("that control takes a number".into()))?;
                    return set(&element, "AXValue", &CFNumber::new_f64(number));
                }
                set(&element, "AXValue", &CFString::from_str(text))
            }
            Do::Select if control.role == "radio" => act(&element, "AXPress"),
            Do::Select => set(&element, "AXSelected", CFBoolean::new(true)),
            Do::Expand | Do::Collapse => {
                let open = CFBoolean::new(action == Do::Expand);
                set(&element, "AXExpanded", open).or_else(|_| set(&element, "AXDisclosing", open))
            }
            Do::ScrollTo => act(&element, "AXScrollToVisible"),
        }
    }
}

// ---------------------------------------------------------------- pictures

fn pixels(image: &CGImage, area: Rect) -> Result<Picture> {
    let (w, h) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    let mut rgba = vec![0u8; w * h * 4];
    let space = CGColorSpace::new_device_rgb();
    let context = unsafe {
        CGBitmapContextCreate(rgba.as_mut_ptr().cast::<c_void>(), w, h, 8, w * 4, space.as_deref(), CGImageAlphaInfo::PremultipliedLast.0)
    };
    let context = context.ok_or_else(|| Trouble::Failed("macOS gave no picture".into()))?;
    let all = CGRect::new(CGPoint::ZERO, CGSize::new(w as f64, h as f64));
    CGContext::draw_image(Some(&context), all, Some(image));
    drop(context);
    Ok(Picture { width: w as u32, height: h as u32, rgba, area })
}

// ScreenCaptureKit, which replaces these, answers only asynchronously and from macOS 14 on.
#[allow(deprecated)]
fn window_picture(shown: &Shown) -> Result<Picture> {
    let options = CGWindowImageOption::BoundsIgnoreFraming | CGWindowImageOption::BestResolution;
    let nowhere = CGRect::new(CGPoint::new(f64::INFINITY, f64::INFINITY), CGSize::ZERO);
    let image = CGWindowListCreateImage(nowhere, CGWindowListOption::OptionIncludingWindow, shown.id, options);
    pixels(&*image.ok_or_else(|| Trouble::Failed("macOS gave no picture".into()))?, shown.bounds)
}

/// The screen without Vizier's windows: macOS puts together a picture of just the others.
#[allow(deprecated)]
fn screen_picture(area: Rect) -> Result<Picture> {
    let ids: Vec<*const c_void> = shown(false).iter().filter(|w| w.pid != own_pid()).map(|w| w.id as usize as *const c_void).collect();
    let image = unsafe {
        let mut ids = ids;
        let list = CFArray::new(None, ids.as_mut_ptr(), ids.len() as isize, std::ptr::null());
        list.and_then(|list| CGWindowListCreateImageFromArray(cg(area), &list, CGWindowImageOption::NominalResolution))
    };
    pixels(&*image.ok_or_else(|| Trouble::Failed("macOS gave no picture".into()))?, area)
}

// ---------------------------------------------------------------- drawing over the screen

/// Above ordinary windows and the Dock's.
const MARK_LEVEL: isize = 25;

thread_local! {
    static MARKS: RefCell<Vec<Retained<NSPanel>>> = const { RefCell::new(vec![]) };
}

fn panel(piece: &Piece, top: f64, main: MainThreadMarker) -> Retained<NSPanel> {
    let green = NSColor::colorWithSRGBRed_green_blue_alpha(0.063, 0.725, 0.506, 1.0);
    let mut label = None;
    let at = match piece {
        Piece::Strip(r) => *r,
        Piece::Label { x, y, text } => {
            let field = NSTextField::labelWithString(&NSString::from_str(text), main);
            field.setFont(Some(&NSFont::systemFontOfSize(12.0)));
            field.setTextColor(Some(&NSColor::whiteColor()));
            field.setAlignment(NSTextAlignment::Center);
            field.sizeToFit();
            let size = field.frame().size;
            let at = Rect::new(*x, *y, size.width as i32 + 16, size.height as i32 + 8);
            field.setFrame(NSRect::new(NSPoint::new(8.0, 4.0), size));
            label = Some(field);
            at
        }
        Piece::Cursor { x, y } => Rect::new(*x - 3, *y - 1, 22, 22),
    };
    let (w, h) = (f64::from(at.w), f64::from(at.h));
    // Cocoa counts from the bottom of the main screen.
    let frame = NSRect::new(NSPoint::new(f64::from(at.x), top - f64::from(at.y) - h), NSSize::new(w, h));
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        frame,
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setIgnoresMouseEvents(true);
    panel.setHidesOnDeactivate(false);
    panel.setHasShadow(false);
    panel.setLevel(MARK_LEVEL);
    panel.setSharingType(NSWindowSharingType::None);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    match piece {
        Piece::Strip(_) => panel.setBackgroundColor(Some(&green)),
        Piece::Label { .. } => {
            panel.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(0.043, 0.043, 0.047, 1.0)));
            if let (Some(view), Some(label)) = (panel.contentView(), label) {
                view.addSubview(&label);
            }
        }
        Piece::Cursor { .. } => {
            panel.setOpaque(false);
            panel.setBackgroundColor(Some(&NSColor::clearColor()));
            let name = NSString::from_str("cursorarrow");
            if let (Some(view), Some(image)) =
                (panel.contentView(), NSImage::imageWithSystemSymbolName_accessibilityDescription(&name, None))
            {
                let picture = NSImageView::imageViewWithImage(&image, main);
                picture.setContentTintColor(Some(&green));
                picture.setFrame(NSRect::new(NSPoint::ZERO, NSSize::new(w, h)));
                view.addSubview(&picture);
            }
        }
    }
    panel.orderFrontRegardless();
    panel
}

fn draw(pieces: Vec<Piece>) {
    DispatchQueue::main().exec_async(move || {
        let Some(main) = MainThreadMarker::new() else { return };
        let top = NSScreen::screens(main).firstObject().map_or(0.0, |s| s.frame().size.height);
        let new: Vec<_> = pieces.iter().map(|p| panel(p, top, main)).collect();
        for old in MARKS.replace(new) {
            old.close();
        }
    });
}

// ---------------------------------------------------------------- the borrowed mouse and keyboard

/// What only hardware counts up: our own events come from a source of our own.
const HARDWARE: [CGEventType; 8] = [
    CGEventType::MouseMoved,
    CGEventType::LeftMouseDown,
    CGEventType::RightMouseDown,
    CGEventType::OtherMouseDown,
    CGEventType::LeftMouseDragged,
    CGEventType::ScrollWheel,
    CGEventType::KeyDown,
    CGEventType::FlagsChanged,
];

fn hardware() -> [u32; 8] {
    HARDWARE.map(|t| CGEventSource::counter_for_event_type(CGEventSourceStateID::HIDSystemState, t))
}

struct Lent {
    source: CFRetained<CGEventSource>,
    window: Shown,
    element: CFRetained<AXUIElement>,
    before: [u32; 8],
    pointer: CGPoint,
    front: Option<CFRetained<AXUIElement>>,
    at: CGPoint,
    buttons: Vec<Button>,
    keys: Vec<Key>,
    clicks: i64,
    last_click: Option<(Instant, CGPoint)>,
}

// Accessibility elements and event sources may be used from any thread, one at a time.
unsafe impl Send for Lent {}

fn focused_app() -> Option<CFRetained<AXUIElement>> {
    unsafe {
        let all = AXUIElement::new_system_wide();
        all.set_messaging_timeout(1.0);
        get_element(&all, "AXFocusedApplication")
    }
}

fn pid(of: &AXUIElement) -> i32 {
    let mut pid = 0;
    unsafe { of.pid(NonNull::from(&mut pid)) };
    pid
}

fn bring_forward(app: &AXUIElement, window: Option<&AXUIElement>) {
    if let Some(window) = window {
        let _ = set(window, "AXMain", CFBoolean::new(true));
        let _ = act(window, "AXRaise");
    }
    let _ = set(app, "AXFrontmost", CFBoolean::new(true));
}

fn key_code(key: Key) -> Option<u16> {
    // The places of the keys on an ANSI keyboard, which macOS counts by.
    const LETTERS: [(char, u16); 47] = [
        ('a', 0), ('s', 1), ('d', 2), ('f', 3), ('h', 4), ('g', 5), ('z', 6), ('x', 7), ('c', 8), ('v', 9), ('b', 11),
        ('q', 12), ('w', 13), ('e', 14), ('r', 15), ('y', 16), ('t', 17), ('1', 18), ('2', 19), ('3', 20), ('4', 21),
        ('6', 22), ('5', 23), ('=', 24), ('9', 25), ('7', 26), ('-', 27), ('8', 28), ('0', 29), (']', 30), ('o', 31),
        ('u', 32), ('[', 33), ('i', 34), ('p', 35), ('l', 37), ('j', 38), ('\'', 39), ('k', 40), (';', 41), ('\\', 42),
        (',', 43), ('/', 44), ('n', 45), ('m', 46), ('.', 47), ('`', 50),
    ];
    const FUNCTION: [u16; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
    Some(match key {
        Key::Ctrl => 59,
        Key::Alt => 58,
        Key::Shift => 56,
        Key::Meta => 55,
        Key::Enter => 36,
        Key::Escape => 53,
        Key::Tab => 48,
        Key::Backspace => 51,
        Key::Delete => 117,
        Key::Space => 49,
        Key::Up => 126,
        Key::Down => 125,
        Key::Left => 123,
        Key::Right => 124,
        Key::Home => 115,
        Key::End => 119,
        Key::PageUp => 116,
        Key::PageDown => 121,
        Key::Function(n) => *FUNCTION.get(usize::from(n).checked_sub(1)?)?,
        Key::Char(c) => LETTERS.iter().find(|(l, _)| *l == c.to_ascii_lowercase())?.1,
    })
}

impl Lent {
    fn flags(&self) -> CGEventFlags {
        self.keys.iter().fold(CGEventFlags(0), |flags, key| {
            flags
                | match key {
                    Key::Ctrl => CGEventFlags::MaskControl,
                    Key::Alt => CGEventFlags::MaskAlternate,
                    Key::Shift => CGEventFlags::MaskShift,
                    Key::Meta => CGEventFlags::MaskCommand,
                    _ => CGEventFlags(0),
                }
        })
    }

    fn post(&self, event: Option<CFRetained<CGEvent>>) -> Result<()> {
        let event = event.ok_or_else(|| Trouble::Failed("macOS did not take the input".into()))?;
        CGEvent::set_flags(Some(&event), self.flags());
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        Ok(())
    }

    fn button(&mut self, button: Button, down: bool) -> Result<()> {
        let (kind, which) = match (button, down) {
            (Button::Left, true) => (CGEventType::LeftMouseDown, CGMouseButton::Left),
            (Button::Left, false) => (CGEventType::LeftMouseUp, CGMouseButton::Left),
            (Button::Middle, true) => (CGEventType::OtherMouseDown, CGMouseButton::Center),
            (Button::Middle, false) => (CGEventType::OtherMouseUp, CGMouseButton::Center),
            (Button::Right, true) => (CGEventType::RightMouseDown, CGMouseButton::Right),
            (Button::Right, false) => (CGEventType::RightMouseUp, CGMouseButton::Right),
        };
        if down {
            // macOS wants to be told that a second click makes a double one.
            let again = self.last_click.is_some_and(|(when, at)| when.elapsed() < Duration::from_millis(400) && at == self.at);
            self.clicks = if again { self.clicks + 1 } else { 1 };
            self.last_click = Some((Instant::now(), self.at));
            self.buttons.push(button);
        } else {
            self.buttons.retain(|b| *b != button);
        }
        let event = CGEvent::new_mouse_event(Some(&self.source), kind, self.at, which);
        CGEvent::set_integer_value_field(event.as_deref(), CGEventField::MouseEventClickState, self.clicks);
        self.post(event)
    }

    fn key(&mut self, key: Key, down: bool) -> Result<()> {
        let code = key_code(key).ok_or_else(|| Trouble::Failed("this keyboard has no such key".into()))?;
        if down {
            self.keys.push(key);
        } else {
            self.keys.retain(|k| *k != key);
        }
        self.post(CGEvent::new_keyboard_event(Some(&self.source), code, down))
    }

    fn move_to(&mut self, to: CGPoint) -> Result<()> {
        self.at = to;
        let kind = if self.buttons.contains(&Button::Left) { CGEventType::LeftMouseDragged } else { CGEventType::MouseMoved };
        self.post(CGEvent::new_mouse_event(Some(&self.source), kind, to, CGMouseButton::Left))
    }

    fn has_pointer(&self) -> bool {
        on_top_at(self.at.x as i32, self.at.y as i32).is_some_and(|top| belongs_to(&top, &self.window))
    }
}

impl Borrowed for Lent {
    fn has_keyboard(&self) -> bool {
        let Some(app) = focused_app().filter(|app| pid(app) == self.window.pid) else { return false };
        get_element(&app, "AXFocusedWindow").is_some_and(|w| w == self.element || get_flag(&w, "AXModal"))
    }

    fn send(&mut self, input: &Input) -> Result<()> {
        match input {
            Input::Move { x, y } => {
                let before = self.at;
                self.at = CGPoint::new(f64::from(*x), f64::from(*y));
                if !self.has_pointer() {
                    self.at = before;
                    return Err(Trouble::WrongWindow);
                }
                self.move_to(self.at)
            }
            Input::Button { button, down } => {
                if *down && !self.has_pointer() {
                    return Err(Trouble::WrongWindow);
                }
                self.button(*button, *down)
            }
            Input::Scroll { steps, sideways } => {
                if !self.has_pointer() {
                    return Err(Trouble::WrongWindow);
                }
                let lines = -steps * 3;
                let (down, right) = if *sideways { (0, lines) } else { (lines, 0) };
                self.post(CGEvent::new_scroll_wheel_event2(Some(&self.source), CGScrollEventUnit::Line, 2, down, right, 0))
            }
            Input::Text(text) => {
                if !self.has_keyboard() {
                    return Err(Trouble::WrongWindow);
                }
                let units: Vec<u16> = text.encode_utf16().collect();
                for down in [true, false] {
                    let event = CGEvent::new_keyboard_event(Some(&self.source), 0, down);
                    unsafe { CGEvent::keyboard_set_unicode_string(event.as_deref(), units.len() as _, units.as_ptr()) };
                    self.post(event)?;
                }
                Ok(())
            }
            Input::Key { key, down } => {
                if *down && !self.has_keyboard() {
                    return Err(Trouble::WrongWindow);
                }
                self.key(*key, *down)
            }
        }
    }

    fn person_acted(&mut self) -> bool {
        hardware() != self.before
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        let person = self.person_acted();
        for button in self.buttons.clone() {
            let _ = self.button(button, false);
        }
        for key in self.keys.clone().into_iter().rev() {
            let _ = self.key(key, false);
        }
        // The person's own movement is not undone.
        if !person {
            let _ = self.move_to(self.pointer);
        }
        if let Some(app) = &self.front {
            let window = get_element(app, "AXFocusedWindow").filter(|_| pid(app) != self.window.pid);
            bring_forward(app, window.as_deref());
        }
    }
}

// ---------------------------------------------------------------- the trait

impl Desktop for MacDesktop {
    fn can(&self) -> Abilities {
        let trusted = unsafe { AXIsProcessTrusted() };
        let access = if trusted {
            Ability::Yes
        } else {
            Ability::NeedsPermission { which: Permission::Accessibility, reason: NEEDS_ACCESS.into() }
        };
        let pictures = if CGPreflightScreenCaptureAccess() {
            Ability::Yes
        } else {
            Ability::NeedsPermission { which: Permission::ScreenRecording, reason: NEEDS_RECORDING.into() }
        };
        Abilities { read: access.clone(), pictures, place: access.clone(), borrow: access, previews: true }
    }

    fn use_screen_at(&self, x: i32, y: i32) {
        *self.screen.lock().unwrap_or_else(|e| e.into_inner()) = (x, y);
    }

    fn windows(&self) -> Result<Vec<Window>> {
        let ordinary = |w: &Shown| w.layer == 0 && w.pid != own_pid() && w.bounds.w > 60 && w.bounds.h > 60;
        Ok(shown(false).into_iter().filter(ordinary).map(Shown::describe).collect())
    }

    fn window(&self, of: Handle) -> Option<Window> {
        match of {
            Handle::Window(id) => find(id).map(Shown::describe),
            Handle::Screen => Some(Window { handle: of, title: "Entire screen".into(), app: String::new(), visible: true }),
        }
    }

    fn bounds(&self, of: Handle) -> Option<Rect> {
        match of {
            Handle::Window(id) => find(id).map(|w| w.bounds),
            Handle::Screen => Some(self.display()),
        }
    }

    fn above(&self, of: Handle) -> Vec<Rect> {
        let Handle::Window(id) = of else { return vec![] };
        shown(false)
            .into_iter()
            .take_while(|w| u64::from(w.id) != id)
            .filter(|w| w.layer == 0 || (w.pid == own_pid() && w.layer != MARK_LEVEL as i32))
            .map(|w| w.bounds)
            .collect()
    }

    fn picture(&self, of: Handle) -> Result<Picture> {
        if !CGPreflightScreenCaptureAccess() {
            return Err(Trouble::NotAllowed(NEEDS_RECORDING.into()));
        }
        match of {
            Handle::Window(id) => window_picture(&find(id).ok_or(Trouble::Gone)?),
            Handle::Screen => screen_picture(self.display()),
        }
    }

    fn read(&self, of: Handle, within: Option<&Control>, limit: usize) -> Result<Reading> {
        let of = match (within, of) {
            (Some(control), _) => control.window,
            (None, Handle::Screen) => match self.windows()?.first() {
                Some(front) => front.handle,
                None => return Ok(Reading { nodes: vec![], truncated: false }),
            },
            (None, window) => window,
        };
        let Handle::Window(id) = of else { return Err(Trouble::Gone) };
        let shown = find(id).ok_or(Trouble::Gone)?;
        let within = within.map(|c| c.id);
        self.read_with(move |r| r.read(&shown, within, limit))
    }

    fn again(&self, control: &Control) -> Result<Node> {
        let control = control.clone();
        let area = self.bounds(control.window);
        self.read_with(move |r| {
            let element = r.element(control.id)?;
            Ok(r.node(&element, control.window, 0, Some(control.id), area)?.0)
        })
    }

    fn act(&self, on: &Control, action: Do, text: Option<&str>) -> Result<()> {
        let Handle::Window(id) = on.window else { return Err(Trouble::Gone) };
        let shown = find(id).ok_or(Trouble::Gone)?;
        let (on, text) = (on.clone(), text.map(str::to_owned));
        self.read_with(move |r| r.act(&on, &shown, action, text.as_deref()))
    }

    fn focus(&self, on: &Control) -> Result<()> {
        let id = on.id;
        self.read_with(move |r| set(&*r.element(id)?, "AXFocused", CFBoolean::new(true)))
    }

    fn place(&self, of: &Control) -> Option<Rect> {
        let Handle::Window(window) = of.window else { return None };
        let window = find(window)?;
        let id = of.id;
        let place = self.read_with(move |r| Ok(bounds_of(&*r.element(id)?))).ok()??;
        // Covered by another window: a mark would point at that one.
        let (x, y) = place.center();
        (!place.is_empty() && belongs_to(&on_top_at(x, y)?, &window)).then_some(place)
    }

    fn at(&self, of: Handle, x: i32, y: i32) -> Option<Node> {
        self.read_with(move |r| {
            let mut found: *const AXUIElement = std::ptr::null();
            let element = unsafe {
                let all = AXUIElement::new_system_wide();
                ok(all.copy_element_at_position(x as f32, y as f32, NonNull::from(&mut found)))?;
                CFRetained::from_raw(NonNull::new(found.cast_mut()).ok_or(Trouble::Gone)?)
            };
            Ok(r.node(&element, of, 0, Some(0), None)?.0)
        })
        .ok()
    }

    fn focused(&self, of: Handle) -> Option<Node> {
        self.read_with(move |r| {
            let app = focused_app().ok_or(Trouble::Gone)?;
            let element = get_element(&app, "AXFocusedUIElement").ok_or(Trouble::Gone)?;
            Ok(r.node(&element, of, 0, Some(0), None)?.0)
        })
        .ok()
    }

    fn borrow(&self, of: Handle) -> Result<Box<dyn Borrowed>> {
        if !unsafe { AXIsProcessTrusted() } {
            return Err(Trouble::NotAllowed(NEEDS_ACCESS.into()));
        }
        let Handle::Window(id) = of else { return Err(Trouble::WrongWindow) };
        let window = find(id).ok_or(Trouble::Gone)?;
        let element = Reader::window(&window)?;
        let failed = || Trouble::Failed("macOS did not lend the mouse and keyboard".into());
        let source = CGEventSource::new(CGEventSourceStateID::Private).ok_or_else(failed)?;
        let pointer = CGEvent::location(CGEvent::new(None).as_deref());
        let front = focused_app();
        let before = hardware();
        let lent = Lent {
            source,
            window,
            element,
            before,
            pointer,
            front,
            at: pointer,
            buttons: vec![],
            keys: vec![],
            clicks: 0,
            last_click: None,
        };
        bring_forward(&Reader::app(lent.window.pid), Some(&lent.element));
        for _ in 0..50 {
            if lent.has_keyboard() {
                return Ok(Box::new(lent));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err(Trouble::WrongWindow)
    }

    fn draw(&self, pieces: &[Piece]) {
        draw(pieces.to_vec());
    }

    fn ask_permission(&self, which: Permission) {
        let page = match which {
            Permission::Accessibility => {
                unsafe {
                    let options = CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
                    AXIsProcessTrustedWithOptions(Some(options.as_opaque()));
                }
                "Privacy_Accessibility"
            }
            Permission::ScreenRecording => {
                CGRequestScreenCaptureAccess();
                "Privacy_ScreenCapture"
            }
        };
        let page = format!("x-apple.systempreferences:com.apple.preference.security?{page}");
        if let Some(url) = NSURL::URLWithString(&NSString::from_str(&page)) {
            NSWorkspace::sharedWorkspace().openURL(&url);
        }
    }

    fn locked(&self) -> bool {
        let Some(session) = CGSessionCopyCurrentDictionary() else { return true };
        let session: CFRetained<Fields> = unsafe { CFRetained::cast_unchecked(session) };
        field(&session, "CGSSessionScreenIsLocked").is_some_and(|v| flag(&v) == Some(true))
    }

    fn let_go(&self, controls: Vec<u64>) {
        let _ = self.reader.ask(move |reader| {
            for id in &controls {
                reader.known.remove(id);
            }
        });
    }

    fn forget(&self) {
        let _ = self.reader.ask(|reader| {
            reader.known.clear();
            reader.woken.clear();
        });
    }
}

/// Shows a window without giving it the keyboard. Called on the main thread.
pub fn show_quietly(window: *mut c_void) {
    // The address is of the island's own window, which lives as long as the app.
    if let Some(window) = unsafe { window.cast::<objc2_app_kit::NSWindow>().as_ref() } {
        window.orderFrontRegardless();
    }
}
