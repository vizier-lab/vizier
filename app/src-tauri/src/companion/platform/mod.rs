//! What companion mode asks of the operating system. One implementation per system; nothing
//! outside this folder asks which system it is.
//!
//! Every call blocks, and may take seconds when the other program is slow to answer, so it is
//! made off the async threads.

use serde::{Deserialize, Serialize};

pub mod fake;
pub mod geometry;

#[cfg(windows)]
pub mod windows;

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "linux")]
pub mod atspi;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub mod wayland;
#[cfg(target_os = "linux")]
pub mod x11;

mod worker;

/// From the top left of the main monitor, over the whole desktop: real pixels on Windows and X11, points on macOS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }

    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

/// The system's own id of something shared. It never leaves the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Handle {
    Window(u64),
    Screen,
}

/// Why the system does not allow something, in words for the person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Ability {
    Yes,
    /// A permission of the system is missing; the person can give it.
    NeedsPermission { which: Permission, reason: String },
    /// This system has no way to do it.
    No { reason: String },
}

impl Ability {
    pub fn is_yes(&self) -> bool {
        *self == Ability::Yes
    }

    pub fn no(reason: impl Into<String>) -> Self {
        Self::No { reason: reason.into() }
    }

    pub fn reason(&self) -> &str {
        match self {
            Ability::Yes => "",
            Ability::NeedsPermission { reason, .. } | Ability::No { reason } => reason,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// Reading and acting on other programs.
    Accessibility,
    /// Pictures of other programs' windows.
    ScreenRecording,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Abilities {
    /// Read the text and controls of other programs, and act on them.
    pub read: Ability,
    pub pictures: Ability,
    /// Say where a control is on screen, so a mark can be drawn there.
    pub place: Ability,
    pub borrow: Ability,
    /// A window's picture can be shown before it is shared. Where not, taking one makes the
    /// system ask the person first.
    pub previews: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub handle: Handle,
    pub title: String,
    pub app: String,
    pub visible: bool,
}

/// Raw pixels, 8-bit RGBA from the top left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Where the picture's top left is on the desktop, and how large it is there.
    pub area: Rect,
}

/// A control as it was read. `id` finds it again in the implementation's own store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    pub id: u64,
    pub window: Handle,
    pub role: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Do {
    Press,
    SetText,
    Toggle,
    Select,
    Expand,
    Collapse,
    ScrollTo,
}

impl Do {
    pub fn word(self) -> &'static str {
        match self {
            Do::Press => "press",
            Do::SetText => "set_text",
            Do::Toggle => "toggle",
            Do::Select => "select",
            Do::Expand => "expand",
            Do::Collapse => "collapse",
            Do::ScrollTo => "scroll_to",
        }
    }
}

/// The state of a control that is scrolled out of view.
pub const OFF_SCREEN: &str = "off screen";

/// One control of a window, in reading order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub control: Control,
    pub depth: u16,
    /// Never set for a password field.
    pub value: Option<String>,
    pub states: Vec<&'static str>,
    pub actions: Vec<Do>,
    pub password: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub nodes: Vec<Node>,
    /// The window has more controls than were read.
    pub truncated: bool,
}

/// Something drawn over the screen. It lets clicks through and never takes the keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Strip(Rect),
    Label { x: i32, y: i32, text: String },
    /// The agent's own cursor; its tip is at the point.
    Cursor { x: i32, y: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// One event of a borrowed mouse or keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Move { x: i32, y: i32 },
    Button { button: Button, down: bool },
    /// Steps of the wheel; positive is down, or right when `sideways`.
    Scroll { steps: i32, sideways: bool },
    Text(String),
    Key { key: Key, down: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Ctrl,
    Alt,
    Shift,
    /// The Windows, Command or Super key.
    Meta,
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Space,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Function(u8),
    Char(char),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The control, window or program is no longer there, or is not what was read.
    Gone,
    /// The program does not offer this.
    CannotAct,
    /// Another window would get the input; nothing was sent.
    WrongWindow,
    /// The system or a permission prevents it.
    NotAllowed(String),
    Failed(String),
}

pub type Result<T> = std::result::Result<T, Trouble>;

pub trait Desktop: Send + Sync {
    fn can(&self) -> Abilities;

    /// The windows a person could share, front to back, without Vizier's own.
    fn windows(&self) -> Result<Vec<Window>>;

    /// `None` once the window is closed.
    fn window(&self, of: Handle) -> Option<Window>;

    fn bounds(&self, of: Handle) -> Option<Rect>;

    /// What covers a window: a frame around it is not drawn over other windows.
    fn above(&self, _of: Handle) -> Vec<Rect> {
        vec![]
    }

    /// Which monitor "the entire screen" is: the one this point is on.
    fn use_screen_at(&self, _x: i32, _y: i32) {}

    /// A picture of one window, whatever covers it, or of the screen without Vizier's windows.
    fn picture(&self, of: Handle) -> Result<Picture>;

    /// The controls of a window, or only those inside `within`, at most `limit`.
    fn read(&self, of: Handle, within: Option<&Control>, limit: usize) -> Result<Reading>;

    /// The control as it is now, by its own id.
    fn again(&self, control: &Control) -> Result<Node>;

    /// Never moves the pointer, takes the keyboard or brings a window forward. It takes no
    /// position and no key on purpose: only [`Desktop::borrow`] can do that.
    fn act(&self, on: &Control, action: Do, text: Option<&str>) -> Result<()>;

    /// Gives the control the keyboard, so keys pressed next go to it. Only while its window is
    /// borrowed: it may bring the window forward.
    fn focus(&self, _on: &Control) -> Result<()> {
        Err(Trouble::CannotAct)
    }

    /// Where the control is, if it can be seen.
    fn place(&self, of: &Control) -> Option<Rect>;

    /// What is at a point of a window, and what has the keyboard in it.
    fn at(&self, of: Handle, x: i32, y: i32) -> Option<Node>;
    fn focused(&self, of: Handle) -> Option<Node>;

    /// Brings the window forward and hands over the mouse and keyboard until it is dropped.
    fn borrow(&self, of: Handle) -> Result<Box<dyn Borrowed>>;

    /// Replaces everything drawn over the screen.
    fn draw(&self, pieces: &[Piece]);

    fn ask_permission(&self, which: Permission);

    /// The person has locked the screen or it is another person's session.
    fn locked(&self) -> bool {
        false
    }

    /// Forgets these controls, which nobody was told about. Readings made only to compare them
    /// would otherwise push out the ones the agent still acts on.
    fn let_go(&self, _controls: Vec<u64>) {}

    /// Forgets the controls that were read and anything the system was asked for.
    fn forget(&self) {}
}

/// The person's mouse and keyboard, lent for one step. Dropping it releases every key and
/// button that is still down and puts the pointer and the front window back.
pub trait Borrowed: Send {
    /// Refuses with [`Trouble::WrongWindow`] when another window would get it.
    fn send(&mut self, input: &Input) -> Result<()>;

    /// Keys pressed now would go to the window that was asked for.
    fn has_keyboard(&self) -> bool;

    /// The person has moved the mouse or pressed a key since the start.
    fn person_acted(&mut self) -> bool;
}

/// The implementation for this system.
pub fn this_system() -> std::sync::Arc<dyn Desktop> {
    #[cfg(windows)]
    return std::sync::Arc::new(windows::WindowsDesktop::new());
    #[cfg(target_os = "macos")]
    return std::sync::Arc::new(macos::MacDesktop::new());
    #[cfg(target_os = "linux")]
    return linux::desktop();
}
