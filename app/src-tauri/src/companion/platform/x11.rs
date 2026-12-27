//! Linux under X11: AT-SPI for reading and acting, the X server for windows, pictures, marks and
//! the borrowed mouse and keyboard.

use std::{
    sync::{Mutex, OnceLock},
    time::Duration,
};

use x11rb::{
    COPY_DEPTH_FROM_PARENT, CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event,
        composite::{ConnectionExt as _, Redirect},
        randr::ConnectionExt as _,
        shape::{ConnectionExt as _, SK, SO},
        xinput::{ConnectionExt as _, Device, EventMask as Watch, XIEventMask},
        xproto::{self, *},
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use super::{
    atspi::{Reader, Top},
    *,
};

const GREEN: u32 = 0x0010_b981;
const DARK: u32 = 0x000b_0b0c;

pub struct X11Desktop {
    reader: Reader,
    server: OnceLock<Option<Server>>,
    marks: Mutex<Vec<xproto::Window>>,
    screen: Mutex<(i32, i32)>,
}

struct Server {
    x: RustConnection,
    root: xproto::Window,
}

fn failed(e: impl std::fmt::Display) -> Trouble {
    Trouble::Failed(e.to_string())
}

impl Server {
    fn new() -> Option<Self> {
        let (x, screen) =
            x11rb::connect(None).inspect_err(|e| tracing::warn!("companion: no X server: {e}")).ok()?;
        let root = x.setup().roots.get(screen)?.root;
        // A window's own picture, also where another one covers it.
        let _ = x.composite_query_version(0, 4).ok()?.reply();
        Some(Self { x, root })
    }

    fn atom(&self, name: &str) -> Atom {
        self.x.intern_atom(false, name.as_bytes()).ok().and_then(|c| c.reply().ok()).map_or(NONE, |r| r.atom)
    }

    fn property(&self, of: xproto::Window, name: &str) -> Option<GetPropertyReply> {
        let name = self.atom(name);
        let reply = self.x.get_property(false, of, name, AtomEnum::ANY, 0, 4096).ok()?.reply().ok()?;
        (reply.format != 0).then_some(reply)
    }

    fn numbers(&self, of: xproto::Window, name: &str) -> Vec<u32> {
        self.property(of, name).and_then(|p| Some(p.value32()?.collect())).unwrap_or_default()
    }

    fn text(&self, of: xproto::Window, name: &str) -> Option<String> {
        Some(String::from_utf8_lossy(&self.property(of, name)?.value).into_owned())
    }

    fn pid(&self, of: xproto::Window) -> u32 {
        self.numbers(of, "_NET_WM_PID").first().copied().unwrap_or(0)
    }

    fn is_ours(&self, window: xproto::Window) -> bool {
        self.pid(window) == std::process::id()
    }

    /// Front to back.
    fn windows(&self) -> Vec<xproto::Window> {
        let mut list = self.numbers(self.root, "_NET_CLIENT_LIST_STACKING");
        list.reverse();
        list
    }

    fn visible(&self, window: xproto::Window) -> bool {
        let hidden = self.atom("_NET_WM_STATE_HIDDEN");
        let mapped = self.x.get_window_attributes(window).ok().and_then(|c| c.reply().ok());
        mapped.is_some_and(|a| a.map_state == MapState::VIEWABLE) && !self.numbers(window, "_NET_WM_STATE").contains(&hidden)
    }

    fn describe(&self, window: xproto::Window) -> Option<super::Window> {
        let title = self.text(window, "_NET_WM_NAME").or_else(|| self.text(window, "WM_NAME"))?;
        // WM_CLASS is two names, each ended by a zero.
        let app = self.text(window, "WM_CLASS").unwrap_or_default();
        let app = app.split('\0').nth(1).unwrap_or_default().to_owned();
        Some(super::Window { handle: Handle::Window(window.into()), title, app, visible: self.visible(window) })
    }

    /// The whole window, with the shadow some programs draw around themselves.
    fn outer(&self, window: xproto::Window) -> Option<Rect> {
        let size = self.x.get_geometry(window).ok()?.reply().ok()?;
        let at = self.x.translate_coordinates(window, self.root, 0, 0).ok()?.reply().ok()?;
        Some(Rect::new(at.dst_x.into(), at.dst_y.into(), size.width.into(), size.height.into()))
    }

    /// Left, right, top and bottom of that shadow.
    fn shadow(&self, window: xproto::Window) -> [i32; 4] {
        match self.numbers(window, "_GTK_FRAME_EXTENTS").as_slice() {
            [l, r, t, b] => [*l as i32, *r as i32, *t as i32, *b as i32],
            _ => [0; 4],
        }
    }

    fn bounds(&self, window: xproto::Window) -> Option<Rect> {
        let r = self.outer(window)?;
        let [left, right, top, bottom] = self.shadow(window);
        Some(Rect::new(r.x + left, r.y + top, r.w - left - right, r.h - top - bottom)).filter(|r| !r.is_empty())
    }

    /// A direct child of the root: the window itself, or the frame its manager put around it.
    fn topmost(&self, mut window: xproto::Window) -> xproto::Window {
        for _ in 0..20 {
            match self.x.query_tree(window).ok().and_then(|c| c.reply().ok()) {
                Some(t) if t.parent != self.root && t.parent != NONE => window = t.parent,
                _ => break,
            }
        }
        window
    }

    /// Whether a click at a point would reach the window or one of its own menus.
    fn is_at(&self, window: xproto::Window, x: i32, y: i32, marks: &[xproto::Window]) -> bool {
        let Ok(Ok(tree)) = self.x.query_tree(self.root).map(|c| c.reply()) else { return false };
        for top in tree.children.into_iter().rev() {
            if marks.contains(&top) {
                continue;
            }
            let shown = self.x.get_window_attributes(top).ok().and_then(|c| c.reply().ok());
            if !shown.is_some_and(|a| a.map_state == MapState::VIEWABLE && a.class == WindowClass::INPUT_OUTPUT) {
                continue;
            }
            if self.outer(top).is_some_and(|r| r.contains(x, y)) {
                let owner = self.numbers(top, "WM_TRANSIENT_FOR").first().copied();
                let pid = self.pid(window);
                return top == self.topmost(window) || owner == Some(window) || (pid != 0 && self.pid(top) == pid);
            }
        }
        false
    }

    fn active(&self) -> xproto::Window {
        self.numbers(self.root, "_NET_ACTIVE_WINDOW").first().copied().unwrap_or(NONE)
    }

    fn activate(&self, window: xproto::Window) -> bool {
        // 2: asked for by the person's own tool, which window managers obey.
        let ask = ClientMessageEvent::new(32, window, self.atom("_NET_ACTIVE_WINDOW"), [2, CURRENT_TIME, 0, 0, 0]);
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = self.x.send_event(false, self.root, mask, ask);
        let _ = self.x.flush();
        for _ in 0..50 {
            if self.active() == window {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    fn picture(&self, of: Drawable, part: Rect, area: Rect) -> Result<Picture> {
        let (w, h) = (part.w as u16, part.h as u16);
        let image = self
            .x
            .get_image(ImageFormat::Z_PIXMAP, of, part.x as i16, part.y as i16, w, h, !0)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        if image.data.len() != usize::from(w) * usize::from(h) * 4 {
            return Err(Trouble::Failed("this screen's colour format is not known".into()));
        }
        let mut rgba = image.data;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Ok(Picture { width: w.into(), height: h.into(), rgba, area })
    }

    fn window_picture(&self, window: xproto::Window) -> Result<Picture> {
        let area = self.bounds(window).ok_or(Trouble::Gone)?;
        let [left, _, top, _] = self.shadow(window);
        let part = Rect::new(left, top, area.w, area.h);
        // Asked for by every compositor already; without one, this keeps covered parts too.
        let _ = self.x.composite_redirect_window(window, Redirect::AUTOMATIC);
        let kept = self.x.generate_id().map_err(failed)?;
        let named = self.x.composite_name_window_pixmap(window, kept).map_err(failed)?.check();
        let picture = self.picture(if named.is_ok() { kept } else { window }, part, area);
        if named.is_ok() {
            let _ = self.x.free_pixmap(kept);
        }
        let _ = self.x.composite_unredirect_window(window, Redirect::AUTOMATIC);
        let _ = self.x.flush();
        picture
    }

    /// A small window that lets clicks through. Its content is its background, so nothing has
    /// to be painted again.
    fn mark(&self, piece: &Piece) -> std::result::Result<xproto::Window, x11rb::errors::ReplyOrIdError> {
        let words = match piece {
            Piece::Label { text, .. } => Some(text.encode_utf16().map(|u| Char2b { byte1: (u >> 8) as u8, byte2: u as u8 }).take(120).collect::<Vec<_>>()),
            _ => None,
        };
        let mut font = None;
        let mut baseline = 0;
        let at = match piece {
            Piece::Strip(r) => *r,
            Piece::Cursor { x, y } => Rect::new(*x, *y, 14, 20),
            Piece::Label { x, y, .. } => {
                let id = self.x.generate_id()?;
                let wide = b"-misc-fixed-medium-r-normal--13-*-*-*-*-*-iso10646-1";
                if self.x.open_font(id, wide)?.check().is_err() {
                    self.x.open_font(id, b"fixed")?.check()?;
                }
                font = Some(id);
                let size = self.x.query_text_extents(id, words.as_deref().unwrap_or_default())?.reply()?;
                baseline = size.font_ascent + 4;
                Rect::new(*x, *y, size.overall_width + 16, i32::from(size.font_ascent + size.font_descent) + 8)
            }
        };
        let window = self.x.generate_id()?;
        let colour = if words.is_some() { DARK } else { GREEN };
        let look = CreateWindowAux::new().override_redirect(1).background_pixel(colour).border_pixel(0);
        let (w, h) = (at.w.max(1) as u16, at.h.max(1) as u16);
        self.x.create_window(COPY_DEPTH_FROM_PARENT, window, self.root, at.x as i16, at.y as i16, w, h, 0, WindowClass::INPUT_OUTPUT, 0, &look)?;
        self.x.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, window, 0, 0, &[])?;
        if let (Some(font), Some(words)) = (font, words) {
            let (paper, pen) = (self.x.generate_id()?, self.x.generate_id()?);
            let depth = self.x.get_geometry(self.root)?.reply()?.depth;
            self.x.create_pixmap(depth, paper, window, w, h)?;
            self.x.create_gc(pen, paper, &CreateGCAux::new().foreground(DARK).background(DARK).font(font))?;
            self.x.poly_fill_rectangle(paper, pen, &[Rectangle { x: 0, y: 0, width: w, height: h }])?;
            self.x.change_gc(pen, &ChangeGCAux::new().foreground(0x00ff_ffff))?;
            self.x.image_text16(paper, pen, 8, baseline, &words)?;
            self.x.change_window_attributes(window, &ChangeWindowAttributesAux::new().background_pixmap(paper))?;
            self.x.free_gc(pen)?;
            self.x.free_pixmap(paper)?;
            self.x.close_font(font)?;
        }
        if matches!(piece, Piece::Cursor { .. }) {
            // An arrow, line by line.
            let rows: Vec<Rectangle> = (0..20i16)
                .map(|y| Rectangle { x: if y < 14 { 0 } else { 4 + (y - 14) / 2 }, y, width: if y < 14 { y as u16 + 1 } else { 4 }, height: 1 })
                .collect();
            self.x.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::UNSORTED, window, 0, 0, &rows)?;
        }
        self.x.map_window(window)?;
        Ok(window)
    }
}

impl Default for X11Desktop {
    fn default() -> Self {
        Self::new()
    }
}

impl X11Desktop {
    pub fn new() -> Self {
        Self { reader: Reader::default(), server: OnceLock::new(), marks: Mutex::default(), screen: Mutex::new((0, 0)) }
    }

    fn server(&self) -> Result<&Server> {
        self.server.get_or_init(Server::new).as_ref().ok_or_else(|| Trouble::NotAllowed("the X server cannot be reached".into()))
    }

    fn marks(&self) -> Vec<xproto::Window> {
        self.marks.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn monitor(&self, server: &Server) -> Option<Rect> {
        let (x, y) = *self.screen.lock().unwrap_or_else(|e| e.into_inner());
        let all = server.x.randr_get_monitors(server.root, true).ok()?.reply().ok()?.monitors;
        let all: Vec<Rect> = all.iter().map(|m| Rect::new(m.x.into(), m.y.into(), m.width.into(), m.height.into())).collect();
        all.iter().find(|m| m.contains(x, y)).or(all.first()).copied()
    }

    /// The window's own description, found by its program and its title.
    fn top(&self, window: u64) -> Result<Top> {
        let server = self.server()?;
        let shown = server.describe(window as u32).ok_or(Trouble::Gone)?;
        let pid = server.pid(window as u32);
        let titled: Vec<Top> = self.reader.tops()?.into_iter().filter(|t| t.title == shown.title).collect();
        // A sandboxed program knows itself by another number, so then the title decides.
        let mut same: Vec<Top> = titled.iter().filter(|t| t.pid == pid).cloned().collect();
        if same.is_empty() {
            same = titled;
        }
        match same.len() {
            1 => Ok(same.remove(0)),
            0 => Err(Trouble::Failed("this program does not say what is in its windows".into())),
            _ => Err(Trouble::Failed("two windows of that program have the same name and cannot be told apart".into())),
        }
    }

    fn target(&self, of: Handle) -> Result<u64> {
        match of {
            Handle::Window(id) => Ok(id),
            Handle::Screen => match self.windows()?.into_iter().find(|w| w.visible).map(|w| w.handle) {
                Some(Handle::Window(id)) => Ok(id),
                _ => Err(Trouble::Gone),
            },
        }
    }
}

impl Desktop for X11Desktop {
    fn can(&self) -> Abilities {
        let server = match self.server() {
            Ok(_) => Ability::Yes,
            Err(_) => Ability::no("the X server cannot be reached"),
        };
        let read = match self.reader.tops() {
            Ok(_) => Ability::Yes,
            Err(Trouble::NotAllowed(why)) => Ability::no(why),
            Err(_) => Ability::no("this desktop's accessibility service does not answer"),
        };
        Abilities { read, pictures: server.clone(), place: server.clone(), borrow: server, previews: true }
    }

    fn use_screen_at(&self, x: i32, y: i32) {
        *self.screen.lock().unwrap_or_else(|e| e.into_inner()) = (x, y);
    }

    fn windows(&self) -> Result<Vec<super::Window>> {
        let server = self.server()?;
        let ordinary = |w: &xproto::Window| {
            let kinds = server.numbers(*w, "_NET_WM_WINDOW_TYPE");
            let not = ["_NET_WM_WINDOW_TYPE_DOCK", "_NET_WM_WINDOW_TYPE_DESKTOP"].map(|k| server.atom(k));
            !server.is_ours(*w) && !kinds.iter().any(|k| not.contains(k))
        };
        Ok(server.windows().into_iter().filter(ordinary).filter_map(|w| server.describe(w)).collect())
    }

    fn window(&self, of: Handle) -> Option<super::Window> {
        match of {
            Handle::Window(id) => self.server().ok()?.describe(id as u32),
            Handle::Screen => Some(super::Window { handle: of, title: "Entire screen".into(), app: String::new(), visible: true }),
        }
    }

    fn bounds(&self, of: Handle) -> Option<Rect> {
        let server = self.server().ok()?;
        match of {
            Handle::Window(id) => server.bounds(id as u32),
            Handle::Screen => self.monitor(server),
        }
    }

    fn above(&self, of: Handle) -> Vec<Rect> {
        let (Handle::Window(id), Ok(server)) = (of, self.server()) else { return vec![] };
        server
            .windows()
            .into_iter()
            .take_while(|w| u64::from(*w) != id)
            .filter(|w| server.visible(*w))
            .filter_map(|w| server.bounds(w))
            .collect()
    }

    fn picture(&self, of: Handle) -> Result<Picture> {
        let server = self.server()?;
        match of {
            Handle::Window(id) => server.window_picture(id as u32),
            Handle::Screen => {
                let area = self.monitor(server).ok_or_else(|| Trouble::Failed("no monitor".into()))?;
                let mut picture = server.picture(server.root, area, area)?;
                let windows: Vec<(Rect, bool)> = server
                    .windows()
                    .into_iter()
                    .filter(|w| server.visible(*w))
                    .filter_map(|w| Some((server.bounds(w)?, server.is_ours(w))))
                    .collect();
                geometry::paint_over(&mut picture, &geometry::own_regions(&windows));
                Ok(picture)
            }
        }
    }

    fn read(&self, of: Handle, within: Option<&Control>, limit: usize) -> Result<Reading> {
        let id = self.target(within.map_or(of, |c| c.window))?;
        self.reader.read(&self.top(id)?, Handle::Window(id), within.map(|c| c.id), limit)
    }

    fn again(&self, control: &Control) -> Result<Node> {
        self.reader.again(control)
    }

    fn act(&self, on: &Control, action: Do, text: Option<&str>) -> Result<()> {
        self.reader.act(on, action, text)
    }

    fn focus(&self, on: &Control) -> Result<()> {
        self.reader.focus(on.id)
    }

    fn place(&self, of: &Control) -> Option<Rect> {
        let Handle::Window(window) = of.window else { return None };
        let server = self.server().ok()?;
        let outer = server.outer(window as u32)?;
        let inside = self.reader.place(of.id)?;
        let place = Rect::new(outer.x + inside.x, outer.y + inside.y, inside.w, inside.h);
        // Covered by another window: a mark would point at that one.
        let (x, y) = place.center();
        server.is_at(window as u32, x, y, &self.marks()).then_some(place)
    }

    fn at(&self, of: Handle, x: i32, y: i32) -> Option<Node> {
        let id = match of {
            Handle::Window(id) => id,
            Handle::Screen => {
                let open = self.windows().ok()?;
                let hit = open.into_iter().find(|w| w.visible && self.bounds(w.handle).is_some_and(|b| b.contains(x, y)))?;
                self.target(hit.handle).ok()?
            }
        };
        let outer = self.server().ok()?.outer(id as u32)?;
        self.reader.at(&self.top(id).ok()?, Handle::Window(id), x - outer.x, y - outer.y)
    }

    fn focused(&self, of: Handle) -> Option<Node> {
        let id = self.target(of).ok()?;
        self.reader.focused(&self.top(id).ok()?, Handle::Window(id))
    }

    fn borrow(&self, of: Handle) -> Result<Box<dyn Borrowed>> {
        let Handle::Window(id) = of else { return Err(Trouble::WrongWindow) };
        let server = Server::new().ok_or_else(|| Trouble::NotAllowed("the X server cannot be reached".into()))?;
        let lent = Lent::new(server, id as u32, self.marks()).map_err(failed)?;
        if !lent.server.activate(lent.window) {
            return Err(Trouble::WrongWindow);
        }
        Ok(Box::new(lent))
    }

    fn draw(&self, pieces: &[Piece]) {
        let Ok(server) = self.server() else { return };
        let mut marks = self.marks.lock().unwrap_or_else(|e| e.into_inner());
        let new = pieces.iter().filter_map(|p| server.mark(p).inspect_err(|e| tracing::warn!("companion: no mark: {e}")).ok()).collect();
        for old in std::mem::replace(&mut *marks, new) {
            let _ = server.x.destroy_window(old);
        }
        let _ = server.x.flush();
    }

    fn ask_permission(&self, _which: Permission) {}

    fn locked(&self) -> bool {
        self.reader.locked()
    }

    fn let_go(&self, controls: Vec<u64>) {
        self.reader.let_go(controls);
    }

    fn forget(&self) {
        self.reader.forget();
    }
}

// ---------------------------------------------------------------- the borrowed mouse and keyboard

struct Lent {
    server: Server,
    window: xproto::Window,
    marks: Vec<xproto::Window>,
    front: xproto::Window,
    pointer: (i32, i32),
    at: (i32, i32),
    /// The server's own devices, which our input comes from.
    not_the_person: Vec<u16>,
    person: bool,
    /// What is still down: the kind of its release, and which key or button.
    held: Vec<(u8, u8)>,
    symbols: Vec<u32>,
    per_key: usize,
    first_key: u8,
    /// A key with nothing on it, lent to characters this keyboard lacks.
    spare: Option<u8>,
    spare_used: bool,
}

fn symbol(of: Key) -> u32 {
    match of {
        Key::Ctrl => 0xffe3,
        Key::Alt => 0xffe9,
        Key::Shift => 0xffe1,
        Key::Meta => 0xffeb,
        Key::Enter => 0xff0d,
        Key::Escape => 0xff1b,
        Key::Tab => 0xff09,
        Key::Backspace => 0xff08,
        Key::Delete => 0xffff,
        Key::Space => 0x20,
        Key::Up => 0xff52,
        Key::Down => 0xff54,
        Key::Left => 0xff51,
        Key::Right => 0xff53,
        Key::Home => 0xff50,
        Key::End => 0xff57,
        Key::PageUp => 0xff55,
        Key::PageDown => 0xff56,
        Key::Function(n) => 0xffbd + u32::from(n),
        Key::Char(c) => symbol_of(c),
    }
}

/// X numbers Latin-1 as itself and everything else from a fixed start.
fn symbol_of(c: char) -> u32 {
    match c as u32 {
        code @ (0x20..=0x7e | 0xa0..=0xff) => code,
        code => 0x0100_0000 + code,
    }
}

impl Lent {
    fn new(server: Server, window: xproto::Window, marks: Vec<xproto::Window>) -> std::result::Result<Self, x11rb::errors::ReplyError> {
        let x = &server.x;
        x.xinput_xi_query_version(2, 2)?.reply()?;
        let devices = x.xinput_xi_query_device(Device::ALL)?.reply()?.infos;
        let not_the_person = devices.iter().filter(|d| String::from_utf8_lossy(&d.name).contains("XTEST")).map(|d| d.deviceid).collect();
        let watch = XIEventMask::RAW_MOTION | XIEventMask::RAW_BUTTON_PRESS | XIEventMask::RAW_KEY_PRESS;
        x.xinput_xi_select_events(server.root, &[Watch { deviceid: Device::ALL_MASTER.into(), mask: vec![watch] }])?.check()?;
        let pointer = x.query_pointer(server.root)?.reply()?;
        let pointer = (i32::from(pointer.root_x), i32::from(pointer.root_y));
        let (first, last) = (x.setup().min_keycode, x.setup().max_keycode);
        let keys = x.get_keyboard_mapping(first, last - first + 1)?.reply()?;
        let per_key = usize::from(keys.keysyms_per_keycode).max(1);
        let spare = keys.keysyms.chunks(per_key).rposition(|k| k.iter().all(|s| *s == 0)).map(|i| first + i as u8);
        let front = server.active();
        Ok(Self {
            server,
            window,
            marks,
            front,
            pointer,
            at: pointer,
            not_the_person,
            person: false,
            held: vec![],
            symbols: keys.keysyms,
            per_key,
            first_key: first,
            spare,
            spare_used: false,
        })
    }

    fn fake(&self, kind: u8, detail: u8, x: i32, y: i32) -> Result<()> {
        self.server.x.xtest_fake_input(kind, detail, CURRENT_TIME, self.server.root, x as i16, y as i16, 0).map_err(failed)?;
        self.server.x.sync().map_err(failed)
    }

    fn hold(&mut self, press: u8, release: u8, detail: u8, down: bool) -> Result<()> {
        if down {
            self.held.push((release, detail));
            self.fake(press, detail, 0, 0)
        } else {
            self.held.retain(|h| *h != (release, detail));
            self.fake(release, detail, 0, 0)
        }
    }

    /// The key a symbol is on, and whether it takes Shift.
    fn key(&self, symbol: u32) -> Option<(u8, bool)> {
        let keys = || self.symbols.chunks(self.per_key).enumerate();
        let find = |level: usize| keys().find(|(_, k)| k.get(level) == Some(&symbol)).map(|(i, _)| self.first_key + i as u8);
        find(0).map(|k| (k, false)).or_else(|| find(1).map(|k| (k, true)))
    }

    fn type_one(&mut self, c: char) -> Result<()> {
        let symbol = symbol_of(c);
        let (key, shift) = match self.key(symbol) {
            Some(found) => found,
            None => {
                let spare = self.spare.ok_or_else(|| Trouble::Failed(format!("this keyboard cannot type {c:?}")))?;
                self.spare_used = true;
                self.server.x.change_keyboard_mapping(1, spare, 1, &[symbol]).map_err(failed)?;
                self.server.x.sync().map_err(failed)?;
                // Programs learn of the change in their own time.
                std::thread::sleep(Duration::from_millis(30));
                (spare, false)
            }
        };
        let shift_key = self.key(0xffe1).map(|k| k.0).filter(|_| shift);
        if let Some(shift) = shift_key {
            self.hold(KEY_PRESS_EVENT, KEY_RELEASE_EVENT, shift, true)?;
        }
        self.hold(KEY_PRESS_EVENT, KEY_RELEASE_EVENT, key, true)?;
        self.hold(KEY_PRESS_EVENT, KEY_RELEASE_EVENT, key, false)?;
        if let Some(shift) = shift_key {
            self.hold(KEY_PRESS_EVENT, KEY_RELEASE_EVENT, shift, false)?;
        }
        Ok(())
    }

    fn has_pointer(&self) -> bool {
        self.server.is_at(self.window, self.at.0, self.at.1, &self.marks)
    }

    fn click(&mut self, button: u8, down: bool) -> Result<()> {
        self.hold(BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, button, down)
    }
}

impl Borrowed for Lent {
    fn has_keyboard(&self) -> bool {
        let active = self.server.active();
        active == self.window || self.server.numbers(active, "WM_TRANSIENT_FOR").first() == Some(&self.window)
    }

    fn send(&mut self, input: &Input) -> Result<()> {
        match input {
            Input::Move { x, y } => {
                self.at = (*x, *y);
                if !self.has_pointer() {
                    return Err(Trouble::WrongWindow);
                }
                self.fake(MOTION_NOTIFY_EVENT, 0, *x, *y)
            }
            Input::Button { button, down } => {
                if *down && !self.has_pointer() {
                    return Err(Trouble::WrongWindow);
                }
                let number = match button {
                    super::Button::Left => 1,
                    super::Button::Middle => 2,
                    super::Button::Right => 3,
                };
                self.click(number, *down)
            }
            Input::Scroll { steps, sideways } => {
                if !self.has_pointer() {
                    return Err(Trouble::WrongWindow);
                }
                let wheel = match (sideways, *steps > 0) {
                    (false, false) => 4,
                    (false, true) => 5,
                    (true, false) => 6,
                    (true, true) => 7,
                };
                for _ in 0..steps.abs() {
                    self.click(wheel, true)?;
                    self.click(wheel, false)?;
                }
                Ok(())
            }
            Input::Text(text) => {
                for c in text.chars() {
                    if !self.has_keyboard() {
                        return Err(Trouble::WrongWindow);
                    }
                    self.type_one(c)?;
                }
                Ok(())
            }
            Input::Key { key, down } => {
                if *down && !self.has_keyboard() {
                    return Err(Trouble::WrongWindow);
                }
                let (code, _) = self.key(symbol(*key)).ok_or_else(|| Trouble::Failed("this keyboard has no such key".into()))?;
                self.hold(KEY_PRESS_EVENT, KEY_RELEASE_EVENT, code, *down)
            }
        }
    }

    fn person_acted(&mut self) -> bool {
        while let Ok(Some(event)) = self.server.x.poll_for_event() {
            let source = match event {
                Event::XinputRawMotion(e) => e.sourceid,
                Event::XinputRawButtonPress(e) => e.sourceid,
                Event::XinputRawKeyPress(e) => e.sourceid,
                _ => continue,
            };
            self.person |= !self.not_the_person.contains(&source);
        }
        self.person
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        let person = self.person_acted();
        while let Some((release, detail)) = self.held.pop() {
            let _ = self.fake(release, detail, 0, 0);
        }
        if let (true, Some(spare)) = (self.spare_used, self.spare) {
            // The last character must have arrived before its key is empty again.
            std::thread::sleep(Duration::from_millis(50));
            let _ = self.server.x.change_keyboard_mapping(1, spare, 1, &[0]);
        }
        // The person's own movement is not undone.
        if !person {
            let _ = self.fake(MOTION_NOTIFY_EVENT, 0, self.pointer.0, self.pointer.1);
        }
        if self.front != NONE && self.front != self.window {
            self.server.activate(self.front);
        }
        let _ = self.server.x.flush();
    }
}
