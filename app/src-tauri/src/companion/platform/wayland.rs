//! Linux under Wayland. Programs are read through AT-SPI as under X11, but a program may not
//! know where another one's window is, watch the mouse, or take a picture on its own: a picture
//! goes through the system's own dialog, and marks and borrowing are not possible.

use std::sync::Mutex;

use super::{
    atspi::{Reader, Top},
    *,
};

const NO_PLACE: &str = "Wayland does not let one program draw on another's window";
const NO_BORROWING: &str = "Wayland does not let Vizier notice when you take over the mouse, so it is never borrowed";

pub struct WaylandDesktop {
    reader: Reader,
    /// Windows get their numbers here, since Wayland gives none.
    windows: Mutex<Vec<Top>>,
    #[cfg(feature = "shell")]
    casts: Mutex<std::collections::HashMap<Handle, cast::Cast>>,
}

impl Default for WaylandDesktop {
    fn default() -> Self {
        Self::new()
    }
}

impl WaylandDesktop {
    pub fn new() -> Self {
        Self {
            reader: Reader::default(),
            windows: Mutex::default(),
            #[cfg(feature = "shell")]
            casts: Mutex::default(),
        }
    }

    /// The open windows, the one in use first, each under the number it keeps.
    fn tops(&self) -> Result<Vec<(u64, Top)>> {
        let open = self.reader.tops()?;
        let mut known = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        let mut out: Vec<(u64, Top)> = open
            .into_iter()
            .map(|top| {
                let i = known.iter().position(|k| k.object == top.object).unwrap_or_else(|| {
                    known.push(top.clone());
                    known.len() - 1
                });
                (i as u64, top)
            })
            .collect();
        out.sort_by_key(|(_, top)| !top.active);
        Ok(out)
    }

    fn top(&self, of: Handle) -> Result<(u64, Top)> {
        let wanted = |(id, top): &(u64, Top)| match of {
            Handle::Window(window) => *id == window,
            Handle::Screen => top.active,
        };
        self.tops()?.into_iter().find(wanted).ok_or(Trouble::Gone)
    }
}

fn describe((id, top): (u64, Top)) -> Window {
    Window { handle: Handle::Window(id), title: top.title, app: top.app, visible: top.visible }
}

impl Desktop for WaylandDesktop {
    fn can(&self) -> Abilities {
        let read = match self.reader.tops() {
            Ok(_) => Ability::Yes,
            Err(Trouble::NotAllowed(why)) => Ability::no(why),
            Err(_) => Ability::no("this desktop's accessibility service does not answer"),
        };
        Abilities { read, pictures: Ability::Yes, place: Ability::no(NO_PLACE), borrow: Ability::no(NO_BORROWING), previews: false }
    }

    fn windows(&self) -> Result<Vec<Window>> {
        Ok(self.tops()?.into_iter().map(describe).collect())
    }

    fn window(&self, of: Handle) -> Option<Window> {
        match of {
            Handle::Window(_) => self.top(of).ok().map(describe),
            Handle::Screen => Some(Window { handle: of, title: "Entire screen".into(), app: String::new(), visible: true }),
        }
    }

    fn bounds(&self, _of: Handle) -> Option<Rect> {
        None
    }

    #[cfg(feature = "shell")]
    fn picture(&self, of: Handle) -> Result<Picture> {
        let mut casts = self.casts.lock().unwrap_or_else(|e| e.into_inner());
        if casts.get(&of).is_none_or(|c| c.has_ended()) {
            casts.insert(of, cast::Cast::ask(of == Handle::Screen)?);
        }
        casts.get(&of).ok_or(Trouble::Gone)?.picture()
    }

    #[cfg(not(feature = "shell"))]
    fn picture(&self, _of: Handle) -> Result<Picture> {
        Err(Trouble::NotAllowed("this build takes no pictures".into()))
    }

    fn read(&self, of: Handle, within: Option<&Control>, limit: usize) -> Result<Reading> {
        let (id, top) = self.top(within.map_or(of, |c| c.window))?;
        self.reader.read(&top, Handle::Window(id), within.map(|c| c.id), limit)
    }

    fn again(&self, control: &Control) -> Result<Node> {
        self.reader.again(control)
    }

    fn act(&self, on: &Control, action: Do, text: Option<&str>) -> Result<()> {
        self.reader.act(on, action, text)
    }

    fn place(&self, _of: &Control) -> Option<Rect> {
        None
    }

    fn at(&self, _of: Handle, _x: i32, _y: i32) -> Option<Node> {
        None
    }

    fn focused(&self, of: Handle) -> Option<Node> {
        let (id, top) = self.top(of).ok()?;
        self.reader.focused(&top, Handle::Window(id))
    }

    fn borrow(&self, _of: Handle) -> Result<Box<dyn Borrowed>> {
        Err(Trouble::NotAllowed(NO_BORROWING.into()))
    }

    fn draw(&self, _pieces: &[Piece]) {}

    fn ask_permission(&self, _which: Permission) {}

    fn locked(&self) -> bool {
        self.reader.locked()
    }

    fn let_go(&self, controls: Vec<u64>) {
        self.reader.let_go(controls);
    }

    fn forget(&self) {
        #[cfg(feature = "shell")]
        self.casts.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.windows.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.reader.forget();
    }
}

/// Pictures through the ScreenCast portal: the system asks the person which window, and sends
/// frames until the cast is dropped.
#[cfg(feature = "shell")]
mod cast {
    use std::{
        os::fd::OwnedFd,
        sync::{Arc, Mutex, mpsc},
        time::Duration,
    };

    use ashpd::desktop::{
        PersistMode,
        screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType},
    };
    use pipewire::{
        self as pw,
        spa::{
            param::{
                ParamType,
                format::{FormatProperties, MediaSubtype, MediaType},
                video::{VideoFormat, VideoInfoRaw},
            },
            pod::{Pod, Value, object, property, serialize::PodSerializer},
            utils::{Direction, Fraction, Rectangle, SpaTypes},
        },
    };

    use super::super::{Picture, Rect, Result, Trouble};

    /// The person may take a while to find the window in the system's dialog.
    const CHOOSING: Duration = Duration::from_secs(120);

    #[derive(Default)]
    struct Seen {
        frame: Option<Picture>,
        ended: bool,
    }

    pub struct Cast {
        seen: Arc<Mutex<Seen>>,
        stop: pw::channel::Sender<()>,
        // Ends the portal's session when dropped.
        _done: tokio::sync::oneshot::Sender<()>,
    }

    impl Drop for Cast {
        fn drop(&mut self) {
            let _ = self.stop.send(());
        }
    }

    fn failed(e: impl std::fmt::Display) -> Trouble {
        Trouble::Failed(format!("the system's window sharing did not work: {e}"))
    }

    async fn choose(screen: bool, ready: mpsc::SyncSender<Result<(OwnedFd, u32)>>, done: tokio::sync::oneshot::Receiver<()>) {
        let ask = async {
            let portal = Screencast::new().await?;
            let session = portal.create_session(Default::default()).await?;
            let sources = if screen { SourceType::MONITOR } else { SourceType::WINDOW };
            let options = SelectSourcesOptions::default()
                .set_cursor_mode(CursorMode::HIDDEN)
                .set_sources(sources | SourceType::empty())
                .set_multiple(false)
                .set_persist_mode(PersistMode::DoNot);
            portal.select_sources(&session, options).await?;
            let chosen = portal.start(&session, None, Default::default()).await?.response()?;
            let node = chosen.streams().first().map(|s| s.pipe_wire_node_id()).ok_or(ashpd::Error::NoResponse)?;
            let remote = portal.open_pipe_wire_remote(&session, Default::default()).await?;
            Ok::<_, ashpd::Error>((session, remote, node))
        };
        match ask.await {
            Ok((session, remote, node)) => {
                let _ = ready.send(Ok((remote, node)));
                let _ = done.await;
                let _ = session.close().await;
            }
            Err(ashpd::Error::Response(_)) => {
                let _ = ready.send(Err(Trouble::NotAllowed("the person did not share a picture in the system's dialog".into())));
            }
            Err(e) => {
                let _ = ready.send(Err(failed(e)));
            }
        }
    }

    fn pixels(data: &[u8], stride: usize, format: &VideoInfoRaw) -> Option<Picture> {
        let (w, h) = (format.size().width as usize, format.size().height as usize);
        let blue_first = matches!(format.format(), VideoFormat::BGRx | VideoFormat::BGRA);
        let mut rgba = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            rgba.extend_from_slice(data.get(y * stride..y * stride + w * 4)?);
        }
        for pixel in rgba.as_chunks_mut::<4>().0 {
            if blue_first {
                pixel.swap(0, 2);
            }
            pixel[3] = 255;
        }
        let area = Rect::new(0, 0, w as i32, h as i32);
        Some(Picture { width: w as u32, height: h as u32, rgba, area })
    }

    /// Receives frames on this thread until told to stop.
    fn receive(remote: OwnedFd, node: u32, seen: &Arc<Mutex<Seen>>, stop: pw::channel::Receiver<()>) -> std::result::Result<(), pw::Error> {
        pw::init();
        let main = pw::main_loop::MainLoopRc::new(None)?;
        let context = pw::context::ContextRc::new(&main, None)?;
        let core = context.connect_fd_rc(remote, None)?;
        let quit = main.clone();
        let _stop = stop.attach(main.loop_(), move |()| quit.quit());
        let stream = pw::stream::StreamBox::new(
            &core,
            "vizier-companion",
            pw::properties::properties! { *pw::keys::MEDIA_TYPE => "Video", *pw::keys::MEDIA_CATEGORY => "Capture", *pw::keys::MEDIA_ROLE => "Screen" },
        )?;
        let (frames, ended, quit) = (seen.clone(), seen.clone(), main.clone());
        let _listener = stream
            .add_local_listener_with_user_data(VideoInfoRaw::default())
            .state_changed(move |_, _, _, now| {
                if matches!(now, pw::stream::StreamState::Unconnected | pw::stream::StreamState::Error(_)) {
                    ended.lock().unwrap_or_else(|e| e.into_inner()).ended = true;
                    quit.quit();
                }
            })
            .param_changed(|_, format, id, param| {
                if let Some(param) = param.filter(|_| id == ParamType::Format.as_raw()) {
                    let _ = format.parse(param);
                }
            })
            .process(move |stream, format| {
                let Some(mut buffer) = stream.dequeue_buffer() else { return };
                let Some(data) = buffer.datas_mut().first_mut() else { return };
                let stride = data.chunk().stride().max(0) as usize;
                if data.chunk().size() == 0 {
                    return;
                }
                if let Some(picture) = data.data().and_then(|bytes| pixels(bytes, stride, format)) {
                    frames.lock().unwrap_or_else(|e| e.into_inner()).frame = Some(picture);
                }
            })
            .register()?;
        let format = object!(
            SpaTypes::ObjectParamFormat,
            ParamType::EnumFormat,
            property!(FormatProperties::MediaType, Id, MediaType::Video),
            property!(FormatProperties::MediaSubtype, Id, MediaSubtype::Raw),
            property!(FormatProperties::VideoFormat, Choice, Enum, Id, VideoFormat::BGRx, VideoFormat::BGRx, VideoFormat::BGRA, VideoFormat::RGBx, VideoFormat::RGBA),
            property!(
                FormatProperties::VideoSize,
                Choice,
                Range,
                Rectangle,
                Rectangle { width: 1920, height: 1080 },
                Rectangle { width: 1, height: 1 },
                Rectangle { width: 16384, height: 16384 }
            ),
            // The latest picture is enough; this is not a video.
            property!(
                FormatProperties::VideoFramerate,
                Choice,
                Range,
                Fraction,
                Fraction { num: 2, denom: 1 },
                Fraction { num: 0, denom: 1 },
                Fraction { num: 5, denom: 1 }
            ),
        );
        let bytes = PodSerializer::serialize(std::io::Cursor::new(vec![]), &Value::Object(format)).map(|(c, _)| c.into_inner()).unwrap_or_default();
        let mut wanted: Vec<&Pod> = Pod::from_bytes(&bytes).into_iter().collect();
        let flags = pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS;
        stream.connect(Direction::Input, Some(node), flags, &mut wanted)?;
        main.run();
        Ok(())
    }

    impl Cast {
        /// Shows the system's dialog and waits for the person.
        pub fn ask(screen: bool) -> Result<Self> {
            let (ready, chosen) = mpsc::sync_channel(1);
            let (keep, done) = tokio::sync::oneshot::channel();
            std::thread::Builder::new()
                .name("companion-portal".into())
                .spawn(move || {
                    if let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
                        runtime.block_on(choose(screen, ready, done));
                    }
                })
                .map_err(failed)?;
            let nobody = || Trouble::NotAllowed("the person did not answer the system's dialog".into());
            let (remote, node) = chosen.recv_timeout(CHOOSING).map_err(|_| nobody())??;
            let seen = Arc::new(Mutex::new(Seen::default()));
            let (stop, stopped) = pw::channel::channel();
            let frames = seen.clone();
            std::thread::Builder::new()
                .name("companion-pictures".into())
                .spawn(move || {
                    if let Err(e) = receive(remote, node, &frames, stopped) {
                        tracing::warn!("companion: no pictures: {e}");
                    }
                    frames.lock().unwrap_or_else(|e| e.into_inner()).ended = true;
                })
                .map_err(failed)?;
            Ok(Self { seen, stop, _done: keep })
        }

        pub fn has_ended(&self) -> bool {
            self.seen.lock().unwrap_or_else(|e| e.into_inner()).ended
        }

        pub fn picture(&self) -> Result<Picture> {
            for _ in 0..50 {
                let seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(frame) = &seen.frame {
                    return Ok(frame.clone());
                }
                if seen.ended {
                    break;
                }
                drop(seen);
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(Trouble::Failed("the system sent no picture".into()))
        }
    }
}
