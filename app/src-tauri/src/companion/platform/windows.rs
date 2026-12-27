//! Windows: UI Automation to read and act, GDI for pictures and what is drawn over the screen,
//! `SendInput` for a borrowed mouse and keyboard.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use ::windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        System::{Com::*, LibraryLoader::GetModuleHandleW, RemoteDesktop::*, Threading::*, Variant::VT_BSTR},
        UI::{Accessibility::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{BOOL, BSTR, PCWSTR, PWSTR, w},
};

use super::{worker::Worker, *};

/// How long another program may take to answer one question.
const ANSWER_MS: u32 = 5_000;
/// Marks our own input, so that anything else is the person's.
const OURS: usize = 0x567a_4372;
const GREEN: COLORREF = COLORREF(0x0081_b910);
const DARK: COLORREF = COLORREF(0x000c_0b0b);

pub struct WindowsDesktop {
    reader: Worker<Option<Reader>>,
    painter: Painter,
    /// The monitor the island is on, which is the one shared as the entire screen.
    screen: Mutex<(i32, i32)>,
}

impl Default for WindowsDesktop {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsDesktop {
    pub fn new() -> Self {
        Self {
            reader: Worker::new("companion-reader", || {
                per_monitor();
                Reader::new().inspect_err(|e| tracing::error!("companion: UI Automation did not start: {e}")).ok()
            }),
            painter: Painter::new(),
            screen: Mutex::new((0, 0)),
        }
    }

    fn read_with<T: Send + 'static>(&self, f: impl FnOnce(&mut Reader) -> Result<T> + Send + 'static) -> Result<T> {
        self.reader.ask(move |reader| match reader {
            Some(reader) => f(reader),
            None => Err(Trouble::NotAllowed("Windows' accessibility interface did not start".into())),
        })?
    }

    fn monitor(&self) -> Rect {
        let (x, y) = *self.screen.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(monitor, &mut info);
            rect(info.rcMonitor)
        }
    }
}

/// Positions are real pixels on every monitor, whatever its scale.
fn per_monitor() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

fn rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

fn hwnd(id: u64) -> HWND {
    HWND(id as usize as *mut c_void)
}

fn id_of(window: HWND) -> u64 {
    window.0 as usize as u64
}

fn is_ours(window: HWND) -> bool {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}

fn text(read: impl Fn(&mut [u16]) -> i32) -> String {
    let mut buffer = [0u16; 512];
    let length = read(&mut buffer).max(0) as usize;
    String::from_utf16_lossy(&buffer[..length.min(buffer.len())])
}

fn title(window: HWND) -> String {
    text(|b| unsafe { GetWindowTextW(window, b) })
}

fn class(window: HWND) -> String {
    text(|b| unsafe { GetClassNameW(window, b) })
}

fn is_cloaked(window: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
    }
    cloaked != 0
}

/// The window without the invisible border Windows puts around it.
fn frame(window: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe {
        DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut r).cast(), size_of::<RECT>() as u32)
            .or_else(|_| GetWindowRect(window, &mut r))
            .ok()?;
    }
    Some(rect(r)).filter(|r| !r.is_empty())
}

fn program(window: HWND) -> String {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let named = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        if named.is_err() {
            return String::new();
        }
        let path = String::from_utf16_lossy(&path[..length as usize]);
        std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

/// Every top-level window, front to back.
fn top_windows() -> Vec<HWND> {
    unsafe extern "system" fn each(window: HWND, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
        list.push(window);
        true.into()
    }
    let mut list: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut list as isize));
    }
    list
}

fn on_screen(window: HWND) -> bool {
    let shown = unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() };
    shown && !is_cloaked(window)
}

fn is_overlay(window: HWND) -> bool {
    is_ours(window) && class(window) == "VizierCompanionMark"
}

/// The window a dialog, menu or drop-down belongs to.
fn root_owner(window: HWND) -> HWND {
    unsafe { GetAncestor(window, GA_ROOTOWNER) }
}

fn belongs_to(window: HWND, to: HWND) -> bool {
    if window.is_invalid() {
        return false;
    }
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    if root == to || root_owner(window) == to {
        return true;
    }
    // Menus have no owner: they belong to the thread that shows them.
    unsafe { class(root) == "#32768" && GetWindowThreadProcessId(root, None) == GetWindowThreadProcessId(to, None) }
}

fn describe(window: HWND) -> Window {
    Window {
        handle: Handle::Window(id_of(window)),
        title: title(window),
        app: program(window),
        visible: on_screen(window),
    }
}

fn may_be_shared(window: HWND) -> bool {
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        IsWindowVisible(window).as_bool()
            && !is_cloaked(window)
            && !is_ours(window)
            && style & WS_EX_TOOLWINDOW.0 == 0
            && (GetWindow(window, GW_OWNER).is_err() || style & WS_EX_APPWINDOW.0 != 0)
            && !title(window).is_empty()
            && !matches!(class(window).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
    }
}

// ---------------------------------------------------------------- reading and acting

struct Reader {
    uia: IUIAutomation2,
    wanted: IUIAutomationCacheRequest,
    known: HashMap<u64, IUIAutomationElement>,
    next: u64,
    /// Chromium builds its tree only once somebody asks, so the first answer is nearly empty.
    woken: Vec<u64>,
}

const PATTERNS: [(UIA_PATTERN_ID, UIA_PROPERTY_ID); 7] = [
    (UIA_InvokePatternId, UIA_IsInvokePatternAvailablePropertyId),
    (UIA_ValuePatternId, UIA_IsValuePatternAvailablePropertyId),
    (UIA_TogglePatternId, UIA_IsTogglePatternAvailablePropertyId),
    (UIA_SelectionItemPatternId, UIA_IsSelectionItemPatternAvailablePropertyId),
    (UIA_ExpandCollapsePatternId, UIA_IsExpandCollapsePatternAvailablePropertyId),
    (UIA_ScrollItemPatternId, UIA_IsScrollItemPatternAvailablePropertyId),
    (UIA_TextPatternId, UIA_IsTextPatternAvailablePropertyId),
];

fn trouble(e: ::windows::core::Error) -> Trouble {
    let code = e.code().0 as u32;
    if code == UIA_E_ELEMENTNOTAVAILABLE {
        Trouble::Gone
    } else if [UIA_E_NOTSUPPORTED, UIA_E_INVALIDOPERATION, UIA_E_ELEMENTNOTENABLED].contains(&code) || e.code() == E_NOTIMPL {
        Trouble::CannotAct
    } else if e.code() == E_ACCESSDENIED {
        Trouble::NotAllowed("Windows does not let Vizier into that program; it may be running as administrator".into())
    } else {
        Trouble::Failed(e.message())
    }
}

// The constants keep the names Windows gives them.
#[allow(non_upper_case_globals)]
fn role(kind: UIA_CONTROLTYPE_ID) -> &'static str {
    match kind {
        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => "button",
        UIA_CheckBoxControlTypeId => "checkbox",
        UIA_ComboBoxControlTypeId => "combobox",
        UIA_EditControlTypeId => "edit",
        UIA_HyperlinkControlTypeId => "link",
        UIA_ImageControlTypeId => "image",
        UIA_ListItemControlTypeId => "listitem",
        UIA_ListControlTypeId => "list",
        UIA_MenuControlTypeId | UIA_MenuBarControlTypeId => "menu",
        UIA_MenuItemControlTypeId => "menuitem",
        UIA_ProgressBarControlTypeId => "progress",
        UIA_RadioButtonControlTypeId => "radio",
        UIA_ScrollBarControlTypeId => "scrollbar",
        UIA_SliderControlTypeId => "slider",
        UIA_SpinnerControlTypeId => "spinner",
        UIA_StatusBarControlTypeId => "status",
        UIA_TabControlTypeId => "tabs",
        UIA_TabItemControlTypeId => "tab",
        UIA_TextControlTypeId => "text",
        UIA_ToolBarControlTypeId => "toolbar",
        UIA_TreeControlTypeId => "tree",
        UIA_TreeItemControlTypeId => "treeitem",
        UIA_GroupControlTypeId => "group",
        UIA_DataGridControlTypeId | UIA_TableControlTypeId => "table",
        UIA_DataItemControlTypeId => "cell",
        UIA_DocumentControlTypeId => "document",
        UIA_WindowControlTypeId => "window",
        UIA_HeaderControlTypeId => "header",
        UIA_HeaderItemControlTypeId => "headeritem",
        UIA_SeparatorControlTypeId => "separator",
        UIA_TitleBarControlTypeId => "titlebar",
        UIA_PaneControlTypeId => "pane",
        _ => "custom",
    }
}

impl Reader {
    fn new() -> ::windows::core::Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let uia: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            // Without this, acting on a control brings its window to the front.
            uia.SetAutoSetFocus(false)?;
            uia.SetConnectionTimeout(ANSWER_MS)?;
            uia.SetTransactionTimeout(ANSWER_MS)?;
            let wanted = uia.CreateCacheRequest()?;
            wanted.SetTreeFilter(&uia.ControlViewCondition()?)?;
            for property in [
                UIA_NamePropertyId,
                UIA_ControlTypePropertyId,
                UIA_IsPasswordPropertyId,
                UIA_IsEnabledPropertyId,
                UIA_IsOffscreenPropertyId,
                UIA_HasKeyboardFocusPropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_ValueValuePropertyId,
                UIA_ValueIsReadOnlyPropertyId,
                UIA_ToggleToggleStatePropertyId,
                UIA_SelectionItemIsSelectedPropertyId,
                UIA_ExpandCollapseExpandCollapseStatePropertyId,
                UIA_LegacyIAccessibleDefaultActionPropertyId,
            ] {
                wanted.AddProperty(property)?;
            }
            for (_, available) in PATTERNS {
                wanted.AddProperty(available)?;
            }
            Ok(Self { uia, wanted, known: HashMap::new(), next: 1, woken: vec![] })
        }
    }

    fn scoped(&self, scope: TreeScope) -> ::windows::core::Result<IUIAutomationCacheRequest> {
        unsafe {
            let request = self.wanted.Clone()?;
            request.SetTreeScope(scope)?;
            Ok(request)
        }
    }

    fn flag(element: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> bool {
        unsafe { element.GetCachedPropertyValue(property) }.ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false)
    }

    fn number(element: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> Option<i32> {
        unsafe { element.GetCachedPropertyValue(property) }.ok().and_then(|v| i32::try_from(&v).ok())
    }

    fn words(element: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> String {
        unsafe { element.GetCachedPropertyValue(property) }
            .ok()
            .filter(|v| v.vt() == VT_BSTR)
            // The value keeps its text; only a copy leaves.
            .map(|v| unsafe { v.Anonymous.Anonymous.Anonymous.bstrVal.to_string() })
            .unwrap_or_default()
    }

    /// A control from what one answer brought along.
    #[allow(non_upper_case_globals)]
    fn node(&mut self, element: &IUIAutomationElement, window: Handle, depth: u16, id: Option<u64>) -> Node {
        let has = |pattern: UIA_PATTERN_ID| {
            PATTERNS.iter().find(|(p, _)| *p == pattern).is_some_and(|(_, available)| Self::flag(element, *available))
        };
        let kind = unsafe { element.CachedControlType() }.unwrap_or_default();
        let role = role(kind);
        let password = unsafe { element.CachedIsPassword() }.is_ok_and(|p| p.as_bool());
        let enabled = unsafe { element.CachedIsEnabled() }.is_ok_and(|e| e.as_bool());
        let writable = has(UIA_ValuePatternId) && !Self::flag(element, UIA_ValueIsReadOnlyPropertyId);
        let invokes = has(UIA_InvokePatternId);
        let toggles = has(UIA_TogglePatternId);
        let selects = has(UIA_SelectionItemPatternId);
        let unfolds = has(UIA_ExpandCollapsePatternId);
        let default_action = !invokes
            && matches!(role, "button" | "link" | "menuitem" | "listitem" | "tab" | "treeitem" | "cell")
            && !Self::words(element, UIA_LegacyIAccessibleDefaultActionPropertyId).is_empty();

        let mut actions = vec![];
        if enabled {
            if invokes || default_action {
                actions.push(Do::Press);
            }
            if writable && !password && !matches!(role, "document" | "link" | "listitem" | "text") {
                actions.push(Do::SetText);
            }
            if toggles {
                actions.push(Do::Toggle);
            }
            if selects {
                actions.push(Do::Select);
            }
        }
        let mut states = vec![];
        if toggles {
            match Self::number(element, UIA_ToggleToggleStatePropertyId) {
                Some(1) => states.push("on"),
                Some(2) => states.push("partly on"),
                _ => states.push("off"),
            }
        }
        if selects && Self::flag(element, UIA_SelectionItemIsSelectedPropertyId) {
            states.push("selected");
        }
        if unfolds {
            let state = Self::number(element, UIA_ExpandCollapseExpandCollapseStatePropertyId).map(ExpandCollapseState);
            match state {
                Some(ExpandCollapseState_Collapsed) => states.push("collapsed"),
                Some(ExpandCollapseState_Expanded | ExpandCollapseState_PartiallyExpanded) => states.push("expanded"),
                _ => {}
            }
            if enabled && state.is_some_and(|s| s != ExpandCollapseState_LeafNode) {
                actions.extend([Do::Expand, Do::Collapse]);
            }
        }
        if !enabled {
            states.push("disabled");
        }
        if unsafe { element.CachedIsOffscreen() }.is_ok_and(|o| o.as_bool()) {
            states.push(super::OFF_SCREEN);
            if has(UIA_ScrollItemPatternId) {
                actions.push(Do::ScrollTo);
            }
        }
        if unsafe { element.CachedHasKeyboardFocus() }.is_ok_and(|f| f.as_bool()) {
            states.push("focused");
        }
        let value = if password {
            None
        } else if has(UIA_ValuePatternId) {
            Some(Self::words(element, UIA_ValueValuePropertyId))
        } else if has(UIA_TextPatternId) && matches!(role, "edit" | "document") {
            Self::document_text(element)
        } else {
            None
        };
        let id = id.unwrap_or_else(|| {
            let id = self.next;
            self.next += 1;
            self.known.insert(id, element.clone());
            id
        });
        Node {
            control: Control {
                id,
                window,
                role: role.into(),
                name: unsafe { element.CachedName() }.map(|n| n.to_string()).unwrap_or_default(),
            },
            depth,
            value,
            states,
            actions,
            password,
        }
    }

    fn document_text(element: &IUIAutomationElement) -> Option<String> {
        unsafe {
            let pattern: IUIAutomationTextPattern = element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            pattern.DocumentRange().ok()?.GetText(4_000).ok().map(|t| t.to_string())
        }
    }

    fn walk(&mut self, element: &IUIAutomationElement, window: Handle, depth: u16, limit: usize, out: &mut Reading) {
        if out.nodes.len() >= limit {
            out.truncated = true;
            return;
        }
        let node = self.node(element, window, depth, None);
        out.nodes.push(node);
        if depth > 60 {
            return;
        }
        unsafe {
            let Ok(children) = element.GetCachedChildren() else { return };
            for i in 0..children.Length().unwrap_or(0) {
                if let Ok(child) = children.GetElement(i) {
                    self.walk(&child, window, depth + 1, limit, out);
                }
            }
        }
    }

    fn read(&mut self, window: HWND, within: Option<u64>, limit: usize) -> Result<Reading> {
        // Old elements are let go of now and then; a ref to one of them reads as stale.
        if self.known.len() > 60_000 {
            self.known.clear();
        }
        let handle = Handle::Window(id_of(window));
        let subtree = self.scoped(TreeScope_Subtree).map_err(trouble)?;
        let mut out = Reading { nodes: vec![], truncated: false };
        if let Some(id) = within {
            let element = self.known.get(&id).ok_or(Trouble::Gone)?.clone();
            let element = unsafe { element.BuildUpdatedCache(&subtree) }.map_err(trouble)?;
            self.walk(&element, handle, 0, limit, &mut out);
            return Ok(out);
        }
        let root = |me: &Self, window| unsafe { me.uia.ElementFromHandleBuildCache(window, &subtree) }.map_err(trouble);
        let mut element = root(self, window)?;
        if !self.woken.contains(&id_of(window)) {
            self.woken.push(id_of(window));
            if class(window).starts_with("Chrome_WidgetWin") || class(window).starts_with("Mozilla") {
                std::thread::sleep(Duration::from_millis(900));
                element = root(self, window)?;
            }
        }
        self.walk(&element, handle, 0, limit, &mut out);
        // Its open dialogs, menus and drop-downs, which are windows of their own.
        for other in top_windows() {
            if other != window && on_screen(other) && !is_ours(other) && belongs_to(other, window) {
                let known = out.nodes.iter().any(|n| {
                    n.depth > 0
                        && self.known.get(&n.control.id).and_then(|e| unsafe { e.CurrentNativeWindowHandle() }.ok()) == Some(other)
                });
                if !known && let Ok(element) = root(self, other) {
                    self.walk(&element, handle, 1, limit, &mut out);
                }
            }
        }
        Ok(out)
    }

    fn again(&mut self, control: &Control) -> Result<Node> {
        let element = self.known.get(&control.id).ok_or(Trouble::Gone)?.clone();
        let request = self.scoped(TreeScope_Element).map_err(trouble)?;
        let element = unsafe { element.BuildUpdatedCache(&request) }.map_err(trouble)?;
        Ok(self.node(&element, control.window, 0, Some(control.id)))
    }

    fn act(&mut self, control: &Control, action: Do, text: Option<&str>) -> Result<()> {
        let element = self.known.get(&control.id).ok_or(Trouble::Gone)?;
        let done = unsafe {
            match action {
                Do::Press => match element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                    Ok(pattern) => pattern.Invoke(),
                    Err(_) => element
                        .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId)
                        .map_err(|_| Trouble::CannotAct)?
                        .DoDefaultAction(),
                },
                Do::SetText => element
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .map_err(|_| Trouble::CannotAct)?
                    .SetValue(&BSTR::from(text.unwrap_or_default())),
                Do::Toggle => element
                    .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                    .map_err(|_| Trouble::CannotAct)?
                    .Toggle(),
                Do::Select => element
                    .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
                    .map_err(|_| Trouble::CannotAct)?
                    .Select(),
                Do::Expand | Do::Collapse => {
                    let pattern = element
                        .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
                        .map_err(|_| Trouble::CannotAct)?;
                    if action == Do::Expand { pattern.Expand() } else { pattern.Collapse() }
                }
                Do::ScrollTo => element
                    .GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)
                    .map_err(|_| Trouble::CannotAct)?
                    .ScrollIntoView(),
            }
        };
        match done {
            // A button that opens a dialog may answer only once the dialog is closed.
            Err(e) if e.code().0 as u32 == UIA_E_TIMEOUT => Ok(()),
            other => other.map_err(trouble),
        }
    }

    fn place(&self, id: u64) -> Option<Rect> {
        unsafe {
            let element = self.known.get(&id)?;
            if element.CurrentIsOffscreen().ok()?.as_bool() {
                return None;
            }
            Some(rect(element.CurrentBoundingRectangle().ok()?)).filter(|r| !r.is_empty())
        }
    }
}

// ---------------------------------------------------------------- pictures

/// Draws into a bitmap of this size and reads it back.
fn bitmap(w: i32, h: i32, draw: impl FnOnce(HDC, HDC) -> bool) -> Result<Vec<u8>> {
    let failed = || Trouble::Failed("Windows gave no picture".into());
    if w <= 0 || h <= 0 {
        return Err(failed());
    }
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let image = CreateCompatibleBitmap(screen, w, h);
        let before = SelectObject(memory, image.into());
        let drawn = draw(memory, screen);
        SelectObject(memory, before);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        let lines = GetDIBits(memory, image, 0, h as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(image.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        if !drawn || lines == 0 {
            return Err(failed());
        }
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Ok(pixels)
    }
}

fn window_picture(window: HWND) -> Result<Picture> {
    let mut outer = RECT::default();
    unsafe { GetWindowRect(window, &mut outer) }.map_err(|_| Trouble::Gone)?;
    let outer = rect(outer);
    let shown = frame(window).ok_or(Trouble::Gone)?;
    let pixels = bitmap(outer.w, outer.h, |memory, _| unsafe {
        // PW_RENDERFULLCONTENT: also what the graphics card draws, as in browsers.
        PrintWindow(window, memory, PRINT_WINDOW_FLAGS(2)).as_bool()
    })?;
    // Without the invisible border.
    let (left, top) = ((shown.x - outer.x).max(0), (shown.y - outer.y).max(0));
    let (w, h) = (shown.w.min(outer.w - left), shown.h.min(outer.h - top));
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for y in top..top + h {
        let start = (y as usize * outer.w as usize + left as usize) * 4;
        rgba.extend_from_slice(&pixels[start..start + w as usize * 4]);
    }
    Ok(Picture { width: w as u32, height: h as u32, rgba, area: Rect::new(outer.x + left, outer.y + top, w, h) })
}

// ---------------------------------------------------------------- drawing over the screen

enum Order {
    Draw(Vec<Piece>),
    Hook(mpsc::SyncSender<bool>),
    Unhook,
}

/// The windows drawn over the screen, and the hooks that notice the person, both on one thread
/// with a message loop.
struct Painter {
    orders: Mutex<mpsc::Sender<Order>>,
    thread: u32,
}

/// Set by the hooks when somebody other than us moves the mouse or presses a key.
static PERSON: AtomicBool = AtomicBool::new(false);
const WM_ORDER: u32 = WM_APP + 1;

unsafe extern "system" fn on_mouse(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 && (*(about.0 as *const MSLLHOOKSTRUCT)).dwExtraInfo != OURS {
            PERSON.store(true, Ordering::SeqCst);
        }
        CallNextHookEx(None, code, what, about)
    }
}

unsafe extern "system" fn on_key(code: i32, what: WPARAM, about: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 && (*(about.0 as *const KBDLLHOOKSTRUCT)).dwExtraInfo != OURS {
            PERSON.store(true, Ordering::SeqCst);
        }
        CallNextHookEx(None, code, what, about)
    }
}

const CURSOR_SIZE: i32 = 22;
const LABEL_FONT: i32 = -13;

fn label_font() -> HFONT {
    unsafe {
        CreateFontW(LABEL_FONT, 0, 0, 0, 500, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"))
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// What a piece's window paints is kept in its title and its first extra word.
unsafe extern "system" fn paint(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut ps);
                let mut area = RECT::default();
                let _ = GetClientRect(window, &mut area);
                let words = title(window);
                let brush = CreateSolidBrush(if words.is_empty() { GREEN } else { DARK });
                FillRect(dc, &area, brush);
                let _ = DeleteObject(brush.into());
                if !words.is_empty() {
                    let font = label_font();
                    let before = SelectObject(dc, font.into());
                    SetBkMode(dc, TRANSPARENT);
                    SetTextColor(dc, COLORREF(0x00ff_ffff));
                    let mut words: Vec<u16> = words.encode_utf16().collect();
                    DrawTextW(dc, &mut words, &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                    SelectObject(dc, before);
                    let _ = DeleteObject(font.into());
                }
                let _ = EndPaint(window, &ps);
                LRESULT(0)
            }
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            _ => DefWindowProcW(window, message, w, l),
        }
    }
}

fn label_size(text: &str) -> (i32, i32) {
    unsafe {
        let dc = GetDC(None);
        let font = label_font();
        let before = SelectObject(dc, font.into());
        let mut size = SIZE::default();
        let words: Vec<u16> = text.encode_utf16().collect();
        let _ = GetTextExtentPoint32W(dc, &words, &mut size);
        SelectObject(dc, before);
        let _ = DeleteObject(font.into());
        ReleaseDC(None, dc);
        (size.cx + 18, size.cy + 8)
    }
}

fn piece_window(piece: &Piece) -> Option<HWND> {
    let (at, words) = match piece {
        Piece::Strip(r) => (*r, String::new()),
        Piece::Label { x, y, text } => {
            let (w, h) = label_size(text);
            (Rect::new(*x, *y, w, h), text.clone())
        }
        Piece::Cursor { x, y } => (Rect::new(*x, *y, CURSOR_SIZE, CURSOR_SIZE), String::new()),
    };
    unsafe {
        let words = wide(&words);
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("VizierCompanionMark"),
            PCWSTR(words.as_ptr()),
            WS_POPUP,
            at.x,
            at.y,
            at.w,
            at.h,
            None,
            None,
            Some(GetModuleHandleW(None).ok()?.into()),
            None,
        )
        .ok()?;
        let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
        // The window owns the region from here on.
        match piece {
            Piece::Cursor { .. } => {
                let shape = [(0, 0), (20, 9), (12, 12), (8, 20)].map(|(x, y)| POINT { x, y });
                SetWindowRgn(window, Some(CreatePolygonRgn(&shape, WINDING)), false);
            }
            Piece::Label { .. } => {
                SetWindowRgn(window, Some(CreateRoundRectRgn(0, 0, at.w + 1, at.h + 1, 10, 10)), false);
            }
            Piece::Strip(_) => {}
        }
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        Some(window)
    }
}

impl Painter {
    fn new() -> Self {
        let (orders, inbox) = mpsc::channel();
        let (started, thread) = mpsc::sync_channel(1);
        let spawned = std::thread::Builder::new().name("companion-marks".into()).spawn(move || unsafe {
            per_monitor();
            let class = WNDCLASSW {
                lpfnWndProc: Some(paint),
                hInstance: GetModuleHandleW(None).map(Into::into).unwrap_or_default(),
                lpszClassName: w!("VizierCompanionMark"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let mut message = MSG::default();
            // Makes the thread's queue, so an order sent right after the start is not lost.
            let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
            let _ = started.send(GetCurrentThreadId());
            let mut shown: Vec<HWND> = vec![];
            let mut hooks: Vec<HHOOK> = vec![];
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                if message.message != WM_ORDER || !message.hwnd.is_invalid() {
                    DispatchMessageW(&message);
                    continue;
                }
                while let Ok(order) = inbox.try_recv() {
                    match order {
                        Order::Draw(pieces) => {
                            let old = std::mem::take(&mut shown);
                            shown = pieces.iter().filter_map(piece_window).collect();
                            for window in old {
                                let _ = DestroyWindow(window);
                            }
                        }
                        Order::Hook(ready) => {
                            PERSON.store(false, Ordering::SeqCst);
                            hooks.extend(SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0));
                            hooks.extend(SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0));
                            let _ = ready.send(hooks.len() >= 2);
                        }
                        Order::Unhook => {
                            for hook in hooks.drain(..) {
                                let _ = UnhookWindowsHookEx(hook);
                            }
                        }
                    }
                }
            }
        });
        if let Err(e) = spawned {
            tracing::error!("companion: the marks could not start: {e}");
        }
        Self { orders: Mutex::new(orders), thread: thread.recv().unwrap_or(0) }
    }

    fn order(&self, order: Order) {
        let _ = self.orders.lock().unwrap_or_else(|e| e.into_inner()).send(order);
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_ORDER, WPARAM(0), LPARAM(0));
        }
    }
}

// ---------------------------------------------------------------- the borrowed mouse and keyboard

struct Lent {
    unhook: mpsc::Sender<Order>,
    thread: u32,
    window: HWND,
    pointer: POINT,
    front: HWND,
    at: (i32, i32),
    held: Vec<INPUT>,
}

// The handles are only numbers; windows are used from any thread.
unsafe impl Send for Lent {}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: OURS } },
    }
}

fn key(code: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: code, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: OURS } },
    }
}

fn send(inputs: &[INPUT]) -> Result<()> {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(Trouble::NotAllowed("Windows did not let Vizier press anything in that program".into()))
    }
}

fn move_to(x: i32, y: i32) -> INPUT {
    let (left, top, w, h) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
        )
    };
    let scaled = |v: i32, size: i32| ((f64::from(v) + 0.5) * 65536.0 / f64::from(size)) as i32;
    mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, scaled(x - left, w), scaled(y - top, h), 0)
}

/// The virtual key, and whether Windows counts it as an extended one.
fn code(of: Key) -> Option<(VIRTUAL_KEY, bool)> {
    Some(match of {
        Key::Ctrl => (VK_CONTROL, false),
        Key::Alt => (VK_MENU, false),
        Key::Shift => (VK_SHIFT, false),
        Key::Meta => (VK_LWIN, true),
        Key::Enter => (VK_RETURN, false),
        Key::Escape => (VK_ESCAPE, false),
        Key::Tab => (VK_TAB, false),
        Key::Backspace => (VK_BACK, false),
        Key::Space => (VK_SPACE, false),
        Key::Delete => (VK_DELETE, true),
        Key::Up => (VK_UP, true),
        Key::Down => (VK_DOWN, true),
        Key::Left => (VK_LEFT, true),
        Key::Right => (VK_RIGHT, true),
        Key::Home => (VK_HOME, true),
        Key::End => (VK_END, true),
        Key::PageUp => (VK_PRIOR, true),
        Key::PageDown => (VK_NEXT, true),
        Key::Function(n) => (VIRTUAL_KEY(VK_F1.0 + u16::from(n) - 1), false),
        Key::Char(c) => {
            let mut units = [0u16; 2];
            let [unit] = c.encode_utf16(&mut units) else { return None };
            let scan = unsafe { VkKeyScanW(*unit) };
            if scan == -1 {
                return None;
            }
            (VIRTUAL_KEY((scan & 0xff) as u16), false)
        }
    })
}

fn bring_forward(window: HWND) -> bool {
    unsafe {
        if GetForegroundWindow() == window {
            return true;
        }
        // Windows lets only the program that got the last input choose the front window, so
        // press a key that does nothing first.
        let _ = send(&[key(VIRTUAL_KEY(0xE8), 0, KEYBD_EVENT_FLAGS(0)), key(VIRTUAL_KEY(0xE8), 0, KEYEVENTF_KEYUP)]);
        let _ = SetForegroundWindow(window);
        for _ in 0..30 {
            if belongs_to(GetForegroundWindow(), window) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }
}

impl Lent {
    fn has_pointer(&self) -> bool {
        let (x, y) = self.at;
        belongs_to(unsafe { WindowFromPoint(POINT { x, y }) }, self.window)
    }

    /// Sends one press or release, and remembers what is still down.
    fn hold(&mut self, down: bool, press: INPUT, release: INPUT) -> Result<()> {
        if down {
            send(&[press])?;
            self.held.push(release);
        } else {
            send(&[release])?;
            self.held.pop();
        }
        Ok(())
    }
}

impl Borrowed for Lent {
    fn has_keyboard(&self) -> bool {
        belongs_to(unsafe { GetForegroundWindow() }, self.window)
    }

    fn send(&mut self, input: &Input) -> Result<()> {
        match input {
            Input::Move { x, y } => {
                self.at = (*x, *y);
                if !self.has_pointer() {
                    return Err(Trouble::WrongWindow);
                }
                send(&[move_to(*x, *y)])
            }
            Input::Button { button, down } => {
                if *down && !self.has_pointer() {
                    return Err(Trouble::WrongWindow);
                }
                let (press, release) = match button {
                    Button::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
                    Button::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
                    Button::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
                };
                self.hold(*down, mouse(press, 0, 0, 0), mouse(release, 0, 0, 0))
            }
            Input::Scroll { steps, sideways } => {
                if !self.has_pointer() {
                    return Err(Trouble::WrongWindow);
                }
                // The upright wheel counts away from the person, the other one to the right.
                let (wheel, way) = if *sideways { (MOUSEEVENTF_HWHEEL, 1) } else { (MOUSEEVENTF_WHEEL, -1) };
                send(&[mouse(wheel, 0, 0, way * steps * WHEEL_DELTA as i32)])
            }
            Input::Text(text) => {
                if !self.has_keyboard() {
                    return Err(Trouble::WrongWindow);
                }
                let keys: Vec<INPUT> = text
                    .encode_utf16()
                    .flat_map(|unit| {
                        [
                            key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE),
                            key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                        ]
                    })
                    .collect();
                send(&keys)
            }
            Input::Key { key: which, down } => {
                if *down && !self.has_keyboard() {
                    return Err(Trouble::WrongWindow);
                }
                let (code, extended) = code(*which).ok_or(Trouble::Failed("this keyboard has no such key".into()))?;
                let scan = unsafe { MapVirtualKeyW(u32::from(code.0), MAPVK_VK_TO_VSC) } as u16;
                let flags = if extended { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
                self.hold(*down, key(code, scan, flags), key(code, scan, flags | KEYEVENTF_KEYUP))
            }
        }
    }

    fn person_acted(&mut self) -> bool {
        PERSON.load(Ordering::SeqCst)
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        let person = PERSON.load(Ordering::SeqCst);
        while let Some(release) = self.held.pop() {
            let _ = send(&[release]);
        }
        // The person's own movement is not undone.
        if !person {
            let _ = send(&[move_to(self.pointer.x, self.pointer.y)]);
        }
        if !self.front.is_invalid() && self.front != self.window {
            bring_forward(self.front);
        }
        let _ = self.unhook.send(Order::Unhook);
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_ORDER, WPARAM(0), LPARAM(0));
        }
    }
}

// ---------------------------------------------------------------- the trait

impl Desktop for WindowsDesktop {
    fn can(&self) -> Abilities {
        Abilities { read: Ability::Yes, pictures: Ability::Yes, place: Ability::Yes, borrow: Ability::Yes, previews: true }
    }

    fn use_screen_at(&self, x: i32, y: i32) {
        *self.screen.lock().unwrap_or_else(|e| e.into_inner()) = (x, y);
    }

    fn windows(&self) -> Result<Vec<Window>> {
        Ok(top_windows().into_iter().filter(|w| may_be_shared(*w)).map(describe).collect())
    }

    fn window(&self, of: Handle) -> Option<Window> {
        match of {
            Handle::Window(id) => unsafe { IsWindow(Some(hwnd(id))) }.as_bool().then(|| describe(hwnd(id))),
            Handle::Screen => Some(Window { handle: of, title: "Entire screen".into(), app: String::new(), visible: true }),
        }
    }

    fn bounds(&self, of: Handle) -> Option<Rect> {
        per_monitor();
        match of {
            Handle::Window(id) => frame(hwnd(id)),
            Handle::Screen => Some(self.monitor()),
        }
    }

    fn above(&self, of: Handle) -> Vec<Rect> {
        per_monitor();
        let Handle::Window(id) = of else { return vec![] };
        top_windows()
            .into_iter()
            .take_while(|w| *w != hwnd(id))
            .filter(|w| on_screen(*w) && !is_overlay(*w) && unsafe { GetWindowLongPtrW(*w, GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT.0 == 0)
            .filter_map(frame)
            .collect()
    }

    fn picture(&self, of: Handle) -> Result<Picture> {
        per_monitor();
        let area = match of {
            Handle::Window(id) => return window_picture(hwnd(id)),
            Handle::Screen => self.monitor(),
        };
        let rgba = bitmap(area.w, area.h, |memory, screen| unsafe {
            BitBlt(memory, 0, 0, area.w, area.h, Some(screen), area.x, area.y, SRCCOPY).is_ok()
        })?;
        let mut picture = Picture { width: area.w as u32, height: area.h as u32, rgba, area };
        let windows: Vec<(Rect, bool)> = top_windows()
            .into_iter()
            .filter(|w| on_screen(*w) && !is_overlay(*w))
            .filter_map(|w| Some((frame(w)?, is_ours(w))))
            .collect();
        geometry::paint_over(&mut picture, &geometry::own_regions(&windows));
        Ok(picture)
    }

    fn read(&self, of: Handle, within: Option<&Control>, limit: usize) -> Result<Reading> {
        let window = match (within, &of) {
            (Some(Control { window: Handle::Window(id), .. }), _) | (None, Handle::Window(id)) => *id,
            _ => match self.windows()?.into_iter().find(|w| w.visible).map(|w| w.handle) {
                Some(Handle::Window(id)) => id,
                _ => return Ok(Reading { nodes: vec![], truncated: false }),
            },
        };
        if !unsafe { IsWindow(Some(hwnd(window))) }.as_bool() {
            return Err(Trouble::Gone);
        }
        let within = within.map(|c| c.id);
        self.read_with(move |r| r.read(hwnd(window), within, limit))
    }

    fn again(&self, control: &Control) -> Result<Node> {
        let control = control.clone();
        self.read_with(move |r| r.again(&control))
    }

    fn act(&self, on: &Control, action: Do, text: Option<&str>) -> Result<()> {
        let (on, text) = (on.clone(), text.map(str::to_owned));
        self.read_with(move |r| r.act(&on, action, text.as_deref()))
    }

    fn focus(&self, on: &Control) -> Result<()> {
        let id = on.id;
        self.read_with(move |r| unsafe { r.known.get(&id).ok_or(Trouble::Gone)?.SetFocus() }.map_err(trouble))
    }

    fn place(&self, of: &Control) -> Option<Rect> {
        per_monitor();
        let (id, Handle::Window(window)) = (of.id, of.window) else { return None };
        let place = self.read_with(move |r| Ok(r.place(id))).ok()??;
        // Covered by another window: a mark would point at that one.
        let (x, y) = place.center();
        belongs_to(unsafe { WindowFromPoint(POINT { x, y }) }, hwnd(window)).then_some(place)
    }

    fn at(&self, of: Handle, x: i32, y: i32) -> Option<Node> {
        self.read_with(move |r| unsafe {
            let request = r.scoped(TreeScope_Element).map_err(trouble)?;
            let element = r.uia.ElementFromPointBuildCache(POINT { x, y }, &request).map_err(trouble)?;
            Ok(r.node(&element, of, 0, Some(0)))
        })
        .ok()
    }

    fn focused(&self, of: Handle) -> Option<Node> {
        self.read_with(move |r| unsafe {
            let request = r.scoped(TreeScope_Element).map_err(trouble)?;
            let element = r.uia.GetFocusedElementBuildCache(&request).map_err(trouble)?;
            Ok(r.node(&element, of, 0, Some(0)))
        })
        .ok()
    }

    fn borrow(&self, of: Handle) -> Result<Box<dyn Borrowed>> {
        per_monitor();
        let Handle::Window(id) = of else { return Err(Trouble::WrongWindow) };
        let window = hwnd(id);
        let (ready, hooked) = mpsc::sync_channel(1);
        self.painter.order(Order::Hook(ready));
        let hooked = hooked.recv_timeout(Duration::from_secs(1)).unwrap_or(false);
        let mut pointer = POINT::default();
        let front = unsafe {
            let _ = GetCursorPos(&mut pointer);
            GetForegroundWindow()
        };
        let unhook = self.painter.orders.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let lent = Lent { unhook, thread: self.painter.thread, window, pointer, front, at: (pointer.x, pointer.y), held: vec![] };
        // Without the hooks the person could not take over, so then nothing is borrowed.
        if !hooked {
            return Err(Trouble::NotAllowed("Windows does not let Vizier notice when you take over".into()));
        }
        if !bring_forward(window) {
            return Err(Trouble::WrongWindow);
        }
        Ok(Box::new(lent))
    }

    fn draw(&self, pieces: &[Piece]) {
        self.painter.order(Order::Draw(pieces.to_vec()));
    }

    fn ask_permission(&self, _which: Permission) {}

    fn locked(&self) -> bool {
        unsafe {
            let (mut buffer, mut length) = (PWSTR::null(), 0);
            let read = WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut buffer, &mut length);
            if read.is_err() || buffer.is_null() {
                return false;
            }
            let info = &*buffer.0.cast::<WTSINFOEXW>();
            // WTS_SESSIONSTATE_LOCK is 0.
            let locked = info.Level == 1 && info.Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32;
            WTSFreeMemory(buffer.0.cast());
            locked
        }
    }

    fn let_go(&self, controls: Vec<u64>) {
        let _ = self.reader.ask(move |reader| {
            if let Some(reader) = reader {
                for id in &controls {
                    reader.known.remove(id);
                }
            }
        });
    }

    fn forget(&self) {
        let _ = self.reader.ask(|reader| {
            if let Some(reader) = reader {
                reader.known.clear();
                reader.woken.clear();
            }
        });
    }
}

/// Shows a window without giving it the keyboard.
pub fn show_quietly(window: isize) {
    let window = HWND(window as *mut c_void);
    unsafe {
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
