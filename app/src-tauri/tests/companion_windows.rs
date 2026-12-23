//! Companion mode on a real window of another program. These open a small test form and, for the
//! borrowing ones, use the mouse and keyboard for a moment, so they run only when asked for:
//! `cargo test --test companion_windows -- --ignored --test-threads=1`.

#![cfg(windows)]

use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use vizier_app::companion::platform::{
    Button, Control, Desktop, Do, Handle, Input, Key, Node, Piece, Rect, Trouble, windows::WindowsDesktop,
};
use windows::Win32::{
    Foundation::POINT,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const FORM: &str = r#"
Add-Type -AssemblyName System.Windows.Forms
$f=New-Object Windows.Forms.Form; $f.Text='TITLE'; $f.StartPosition='Manual'; $f.Left=80;$f.Top=520;$f.Width=420;$f.Height=320
$t=New-Object Windows.Forms.TextBox; $t.AccessibleName='Name'; $t.Top=10
$p=New-Object Windows.Forms.TextBox; $p.AccessibleName='Secret'; $p.UseSystemPasswordChar=$true; $p.Text='hunter2'; $p.Top=40
$c=New-Object Windows.Forms.CheckBox; $c.Text='Agree'; $c.Top=70
$b=New-Object Windows.Forms.Button; $b.Text='Go'; $b.Top=100; $b.Add_Click({$c.Text="went $($t.Text)"})
$f.Controls.AddRange(@($t,$p,$c,$b)); [Windows.Forms.Application]::Run($f)
"#;

struct Form {
    child: Child,
    handle: Handle,
}

impl Drop for Form {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn form(desktop: &WindowsDesktop, title: &str) -> Form {
    let child = Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &FORM.replace("TITLE", title)])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut form = Form { child, handle: Handle::Screen };
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        if let Some(window) = desktop.windows().unwrap().into_iter().find(|w| w.title == title) {
            form.handle = window.handle;
            std::thread::sleep(Duration::from_millis(500));
            return form;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the form did not open");
}

fn find(desktop: &WindowsDesktop, form: &Form, role: &str, name: &str) -> Node {
    let reading = desktop.read(form.handle, None, 500).unwrap();
    let found = reading.nodes.iter().find(|n| n.control.role == role && n.control.name.starts_with(name)).cloned();
    found.unwrap_or_else(|| panic!("no {role} {name}: {:#?}", reading.nodes))
}

fn pointer() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.unwrap();
    (p.x, p.y)
}

fn front() -> isize {
    unsafe { GetForegroundWindow() }.0 as isize
}

#[test]
#[ignore = "opens a window"]
fn it_reads_and_acts_without_the_mouse_or_the_front_window() {
    let desktop = WindowsDesktop::new();
    let first = form(&desktop, "Companion test one");
    // A second one in front of it, so acting on the first is work in the background.
    let _second = form(&desktop, "Companion test two");
    let before = (pointer(), front());

    let name = find(&desktop, &first, "edit", "Name");
    desktop.act(&name.control, Do::SetText, Some("Ann")).unwrap();
    assert_eq!(desktop.again(&name.control).unwrap().value.as_deref(), Some("Ann"));

    let agree = find(&desktop, &first, "checkbox", "Agree");
    assert!(agree.states.contains(&"off"));
    desktop.act(&agree.control, Do::Toggle, None).unwrap();
    assert!(desktop.again(&agree.control).unwrap().states.contains(&"on"));

    desktop.act(&find(&desktop, &first, "button", "Go").control, Do::Press, None).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    find(&desktop, &first, "checkbox", "went Ann");

    let secret = find(&desktop, &first, "edit", "Secret");
    assert!(secret.password && secret.value.is_none() && !secret.actions.contains(&Do::SetText));

    assert_eq!(front(), before.1, "the front window did not change");
    assert_eq!(pointer(), before.0, "the pointer did not move (do not touch the mouse during this test)");
}

#[test]
#[ignore = "opens a window"]
fn a_picture_shows_the_window() {
    let desktop = WindowsDesktop::new();
    let form = form(&desktop, "Companion test picture");
    let picture = desktop.picture(form.handle).unwrap();
    assert_eq!(Some(picture.area), desktop.bounds(form.handle));
    let first = &picture.rgba[..4];
    assert!(picture.rgba.as_chunks::<4>().0.iter().any(|p| p != first), "not one flat colour");

    desktop.use_screen_at(100, 100);
    let screen = desktop.picture(Handle::Screen).unwrap();
    assert_eq!((screen.width as i32, screen.height as i32), (screen.area.w, screen.area.h));
}

#[test]
#[ignore = "opens a window"]
fn marks_let_clicks_through_and_take_nothing() {
    let desktop = WindowsDesktop::new();
    let form = form(&desktop, "Companion test marks");
    let go = find(&desktop, &form, "button", "Go").control;
    let at = desktop.place(&go).expect("the button can be seen");
    let before = front();
    let (x, y) = at.center();
    desktop.draw(&[Piece::Strip(at), Piece::Label { x, y: y - 30, text: "Click Go".into() }, Piece::Cursor { x, y }]);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(front(), before);
    assert_eq!(desktop.place(&go), Some(at), "what is under a mark is still the form");
    desktop.draw(&[]);
}

fn go_events(at: Rect) -> [Input; 3] {
    let (x, y) = at.center();
    [Input::Move { x, y }, Input::Button { button: Button::Left, down: true }, Input::Button { button: Button::Left, down: false }]
}

#[test]
#[ignore = "uses the mouse and keyboard for a moment"]
fn a_borrowed_step_gives_everything_back() {
    let desktop = WindowsDesktop::new();
    let first = form(&desktop, "Companion test lend");
    let _second = form(&desktop, "Companion test front");
    let before = (pointer(), front());
    let name: Control = find(&desktop, &first, "edit", "Name").control;
    {
        let mut lent = desktop.borrow(first.handle).unwrap();
        let place = desktop.place(&name).expect("in front now");
        for event in go_events(place) {
            lent.send(&event).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        lent.send(&Input::Text("Zoë 你好".into())).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert!(!lent.person_acted(), "our own input is not the person's");
        lent.send(&Input::Key { key: Key::Shift, down: true }).unwrap();
    }
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(desktop.again(&name).unwrap().value.as_deref(), Some("Zoë 你好"));
    assert_eq!((pointer(), front()), before);
    assert_eq!(unsafe { GetAsyncKeyState(i32::from(VK_SHIFT.0)) } as u16 & 0x8000, 0, "Shift was let go");
}

#[test]
#[ignore = "uses the mouse and keyboard for a moment"]
fn the_person_and_other_windows_stop_a_borrowed_step() {
    let desktop = WindowsDesktop::new();
    let form = form(&desktop, "Companion test stop");
    let mut lent = desktop.borrow(form.handle).unwrap();
    assert!(!lent.person_acted());
    // Input without our mark stands for the person's.
    let nudge = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 1, dy: 1, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } },
    };
    unsafe { SendInput(&[nudge], size_of::<INPUT>() as i32) };
    std::thread::sleep(Duration::from_millis(100));
    assert!(lent.person_acted());
    let outside = desktop.bounds(form.handle).unwrap();
    let away = Input::Move { x: outside.x + outside.w + 200, y: outside.y + 5 };
    assert_eq!(lent.send(&away), Err(Trouble::WrongWindow));
}
