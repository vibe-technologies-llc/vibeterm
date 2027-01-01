use std::{
    ffi::{OsStr, OsString},
    fmt::{self, Write as _},
    io::{self, Read, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        net::UnixStream,
    },
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex};
use vibeterm_pty::{Origin, origin_of_peer};
use vibeterm_ui::{PaneId, Side};

use crate::{
    cli::SplitSide,
    error::{Error, Result},
    house::{House, WindowId},
    joining::{is_door_folder_trusted, is_peer_ours},
    news::News,
};

pub const MAGIC: [u8; 4] = *b"VBTM";
pub const PROTOCOL_VERSION: u16 = 3;
pub const HEADER_LEN: usize = 12;
pub const MOST_CONTROL_BYTES: usize = 1 << 20;
pub const LONGEST_ANSWER: Duration = Duration::from_secs(5);
pub const MOST_PEERS: usize = 32;

pub const KIND_LAUNCH: u8 = 1;
pub const KIND_WELCOME: u8 = 2;
pub const KIND_ASK: u8 = 3;
pub const KIND_ANSWER: u8 = 4;
pub const KIND_WRONG_VERSION: u8 = 5;

const MOST_ITEMS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub version: u16,
    pub kind: u8,
    pub length: u32,
}

#[derive(Debug)]
pub enum FrameError {
    Io(io::Error),
    BadMagic,
    TooLong,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Default,
    Window(u64),
    Tab(u64),
    Pane(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    List,
    OpenTab {
        target: Target,
        folder: Option<PathBuf>,
        execute: Vec<OsString>,
    },
    Split {
        pane: Option<u64>,
        side: SplitSide,
        folder: Option<PathBuf>,
        execute: Vec<OsString>,
    },
    Focus {
        target: Target,
        token: Option<String>,
    },
    Send {
        pane: Option<u64>,
        text: String,
        enter: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneListing {
    pub id: u64,
    pub title: String,
    pub folder: Option<String>,
    pub host: Option<String>,
    pub focused: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabListing {
    pub id: u64,
    pub title: String,
    pub focused: bool,
    pub panes: Vec<PaneListing>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowListing {
    pub id: u64,
    pub focused: bool,
    pub tabs: Vec<TabListing>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    pub window: u64,
    pub tab: u64,
    pub pane: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error(
        "programs inside a pane are not allowed to tell vibeterm what to do (set terminal.obeys-programs-inside to allow it)"
    )]
    FromInside,
    #[error("could not tell where this command was started from, so it was refused")]
    UnknownOrigin,
    #[error("no window is open")]
    NoWindowOpen,
    #[error("there is no window {id}")]
    NoSuchWindow { id: u64 },
    #[error("there is no tab {id}")]
    NoSuchTab { id: u64 },
    #[error("there is no pane {id}")]
    NoSuchPane { id: u64 },
    #[error("pane {id} has ended")]
    PaneEnded { id: u64 },
    #[error("there is no room to split that pane")]
    NoRoomToSplit,
    #[error("refused to send text to a pane that hides what is typed")]
    HidesInput,
    #[error("refused to send text to a pane asking for a password")]
    AsksForPassword,
    #[error("refused to send text to a pane on production host {host}")]
    ProductionHost { host: String },
    #[error(
        "refused to send text with line breaks without --enter to a pane that does not bracket pastes"
    )]
    WouldRunWithoutEnter,
    #[error("{} is not a folder", path.display())]
    NotAFolder { path: PathBuf },
    #[error("could not start {}", program.display())]
    CouldNotStart { program: PathBuf, code: Option<i32> },
    #[error("the window closed before answering")]
    WindowClosed,
    #[error("too many commands are waiting at once")]
    TooManyPeers,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Listed(Vec<WindowListing>),
    Opened(Opened),
    Done,
    Refused(Refusal),
}

struct SlotState<T> {
    value: Option<T>,
    is_closed: bool,
}

struct Slot<T> {
    state: Mutex<SlotState<T>>,
    ready: Condvar,
}

pub struct Reply<T> {
    slot: Arc<Slot<T>>,
}

pub struct AnswerReceiver<T> {
    slot: Arc<Slot<T>>,
}

pub enum Recv<T> {
    Ready(T),
    Closed,
    TimedOut,
}

pub fn reply_channel<T>() -> (Reply<T>, AnswerReceiver<T>) {
    let slot = Arc::new(Slot {
        state: Mutex::new(SlotState {
            value: None,
            is_closed: false,
        }),
        ready: Condvar::new(),
    });

    (
        Reply {
            slot: Arc::clone(&slot),
        },
        AnswerReceiver { slot },
    )
}

impl<T> Reply<T> {
    pub fn send(self, value: T) {
        let mut state = self.slot.state.lock();

        state.value = Some(value);
        state.is_closed = true;
        self.slot.ready.notify_one();
    }
}

impl<T> Drop for Reply<T> {
    fn drop(&mut self) {
        let mut state = self.slot.state.lock();

        if !state.is_closed {
            state.is_closed = true;
            self.slot.ready.notify_one();
        }
    }
}

impl<T> AnswerReceiver<T> {
    pub fn recv_until(&self, deadline: Instant) -> Recv<T> {
        let mut state = self.slot.state.lock();

        loop {
            if let Some(value) = state.value.take() {
                return Recv::Ready(value);
            }

            if state.is_closed {
                return Recv::Closed;
            }

            if self.slot.ready.wait_until(&mut state, deadline).timed_out() {
                if let Some(value) = state.value.take() {
                    return Recv::Ready(value);
                }

                return if state.is_closed {
                    Recv::Closed
                } else {
                    Recv::TimedOut
                };
            }
        }
    }
}

pub enum ToldOrder {
    List {
        reply: Reply<WindowListing>,
    },
    OpenTab {
        target: Target,
        folder: Option<PathBuf>,
        execute: Vec<OsString>,
        reply: Reply<std::result::Result<Opened, Refusal>>,
    },
    Split {
        pane: Option<PaneId>,
        side: Side,
        folder: Option<PathBuf>,
        execute: Vec<OsString>,
        reply: Reply<std::result::Result<Opened, Refusal>>,
    },
    Focus {
        target: Target,
        token: Option<String>,
        reply: Reply<std::result::Result<(), Refusal>>,
    },
    Send {
        pane: Option<PaneId>,
        text: String,
        enter: bool,
        reply: Reply<std::result::Result<(), Refusal>>,
    },
}

impl fmt::Debug for ToldOrder {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::List { .. } => formatter.write_str("ToldOrder::List"),
            Self::OpenTab { target, .. } => formatter
                .debug_struct("ToldOrder::OpenTab")
                .field("target", target)
                .finish_non_exhaustive(),
            Self::Split { pane, side, .. } => formatter
                .debug_struct("ToldOrder::Split")
                .field("pane", pane)
                .field("side", side)
                .finish_non_exhaustive(),
            Self::Focus { target, .. } => formatter
                .debug_struct("ToldOrder::Focus")
                .field("target", target)
                .finish_non_exhaustive(),
            Self::Send { pane, enter, .. } => formatter
                .debug_struct("ToldOrder::Send")
                .field("pane", pane)
                .field("enter", enter)
                .finish_non_exhaustive(),
        }
    }
}

pub fn write_frame(stream: &mut impl Write, kind: u8, body: &[u8]) -> io::Result<()> {
    write_frame_version(stream, PROTOCOL_VERSION, kind, body)
}

pub fn write_frame_version(
    stream: &mut impl Write,
    version: u16,
    kind: u8,
    body: &[u8],
) -> io::Result<()> {
    let length = u32::try_from(body.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
    let mut header = [0_u8; HEADER_LEN];

    header[0..4].copy_from_slice(&MAGIC);
    header[4..6].copy_from_slice(&version.to_le_bytes());
    header[6] = kind;
    header[7] = 0;
    header[8..12].copy_from_slice(&length.to_le_bytes());

    stream.write_all(&header)?;

    if !body.is_empty() {
        stream.write_all(body)?;
    }

    Ok(())
}

pub fn write_wrong_version(stream: &mut impl Write) -> io::Result<()> {
    write_frame(stream, KIND_WRONG_VERSION, &[])
}

pub fn read_header(stream: &mut impl Read) -> std::result::Result<Header, FrameError> {
    let mut bytes = [0_u8; HEADER_LEN];

    stream.read_exact(&mut bytes).map_err(FrameError::Io)?;

    if bytes[0..4] != MAGIC {
        return Err(FrameError::BadMagic);
    }

    Ok(Header {
        version: u16::from_le_bytes([bytes[4], bytes[5]]),
        kind: bytes[6],
        length: u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]),
    })
}

pub fn read_body(
    stream: &mut impl Read,
    length: u32,
    limit: usize,
) -> std::result::Result<Vec<u8>, FrameError> {
    let length = usize::try_from(length).map_err(|_| FrameError::TooLong)?;

    if length > limit {
        return Err(FrameError::TooLong);
    }

    let mut body = vec![0_u8; length];

    if length > 0 {
        stream.read_exact(&mut body).map_err(FrameError::Io)?;
    }

    Ok(body)
}

pub fn ask(door: &Path, request: &Ask) -> Result<Answer> {
    if !is_door_folder_trusted(door) {
        return Err(Error::NotRunning);
    }

    let mut stream = UnixStream::connect(door).map_err(|source| match source.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => Error::NotRunning,
        _ => Error::TalkFailed { source },
    })?;

    if !is_peer_ours(&stream) {
        return Err(Error::NotRunning);
    }

    stream
        .set_read_timeout(Some(LONGEST_ANSWER))
        .map_err(|source| Error::TalkFailed { source })?;
    stream
        .set_write_timeout(Some(LONGEST_ANSWER))
        .map_err(|source| Error::TalkFailed { source })?;

    ask_over(&mut stream, request)
}

fn ask_over(stream: &mut (impl Read + Write), request: &Ask) -> Result<Answer> {
    let body = request.written();

    if body.len() > MOST_CONTROL_BYTES {
        return Err(Error::RequestTooLong);
    }

    write_frame(stream, KIND_ASK, &body).map_err(map_talk_error)?;

    let header = match read_header(stream) {
        Ok(header) => header,
        Err(FrameError::BadMagic) => return Err(Error::BadAnswer),
        Err(FrameError::TooLong) => return Err(Error::AnswerTooLong),

        Err(FrameError::Io(source)) if source.kind() == io::ErrorKind::UnexpectedEof => {
            return Err(Error::BadAnswer);
        }

        Err(FrameError::Io(source)) => return Err(map_talk_error(source)),
    };

    if header.version != PROTOCOL_VERSION || header.kind == KIND_WRONG_VERSION {
        return Err(Error::WrongProtocolVersion {
            ours: PROTOCOL_VERSION,
            theirs: header.version,
        });
    }

    if header.kind != KIND_ANSWER {
        return Err(Error::BadAnswer);
    }

    let reply = match read_body(stream, header.length, MOST_CONTROL_BYTES) {
        Ok(reply) => reply,
        Err(FrameError::TooLong) => return Err(Error::AnswerTooLong),
        Err(FrameError::BadMagic) => return Err(Error::BadAnswer),

        Err(FrameError::Io(source)) if source.kind() == io::ErrorKind::UnexpectedEof => {
            return Err(Error::BadAnswer);
        }

        Err(FrameError::Io(source)) => return Err(map_talk_error(source)),
    };

    let answer = Answer::read(&reply).ok_or(Error::BadAnswer)?;

    match answer {
        Answer::Refused(refusal) => Err(error_from_refusal(refusal)),
        other => Ok(other),
    }
}

fn map_talk_error(source: io::Error) -> Error {
    match source.kind() {
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Error::TimedOut,
        _ => Error::TalkFailed { source },
    }
}

fn error_from_refusal(refusal: Refusal) -> Error {
    match refusal {
        Refusal::CouldNotStart {
            program,
            code: Some(code),
        } => Error::NotStartedThere {
            program,
            source: io::Error::from_raw_os_error(code),
        },
        other => Error::Refused(Box::new(other)),
    }
}

pub fn handle_ask(stream: &mut UnixStream, body: &[u8], house: &Arc<House>) -> io::Result<()> {
    let _ = stream.set_write_timeout(Some(LONGEST_ANSWER));

    let answer = if !house.obeys_programs_inside() {
        match origin_of_peer(stream, &house.pane_origins()) {
            Origin::Outside => match Ask::read(body) {
                Some(request) => dispatch(request, house),
                None => return Err(io::Error::from(io::ErrorKind::InvalidData)),
            },
            Origin::Inside => Answer::Refused(Refusal::FromInside),
            Origin::Unknown => Answer::Refused(Refusal::UnknownOrigin),
        }
    } else {
        match Ask::read(body) {
            Some(request) => dispatch(request, house),
            None => return Err(io::Error::from(io::ErrorKind::InvalidData)),
        }
    };

    write_frame(stream, KIND_ANSWER, &answer.written())
}

pub fn write_too_many_peers(stream: &mut UnixStream) -> io::Result<()> {
    let answer = Answer::Refused(Refusal::TooManyPeers);

    write_frame(stream, KIND_ANSWER, &answer.written())
}

fn dispatch(request: Ask, house: &Arc<House>) -> Answer {
    let deadline = Instant::now() + LONGEST_ANSWER;

    match request {
        Ask::List => dispatch_list(house, deadline),

        Ask::OpenTab {
            target,
            folder,
            execute,
        } => {
            if let Some(path) = &folder
                && !path.is_dir()
            {
                return Answer::Refused(Refusal::NotAFolder { path: path.clone() });
            }

            let window = match house.window_for(target) {
                Ok(window) => window,
                Err(refusal) => return Answer::Refused(refusal),
            };
            let (reply, receiver) = reply_channel();

            if !house.tell(
                window,
                News::Told(Box::new(ToldOrder::OpenTab {
                    target,
                    folder,
                    execute,
                    reply,
                })),
            ) {
                return Answer::Refused(Refusal::WindowClosed);
            }

            match receiver.recv_until(deadline) {
                Recv::Ready(Ok(opened)) => Answer::Opened(opened),
                Recv::Ready(Err(refusal)) => Answer::Refused(refusal),
                Recv::Closed | Recv::TimedOut => Answer::Refused(Refusal::WindowClosed),
            }
        }

        Ask::Split {
            pane,
            side,
            folder,
            execute,
        } => {
            if let Some(path) = &folder
                && !path.is_dir()
            {
                return Answer::Refused(Refusal::NotAFolder { path: path.clone() });
            }

            let target = pane.map_or(Target::Default, Target::Pane);
            let window = match house.window_for(target) {
                Ok(window) => window,
                Err(refusal) => return Answer::Refused(refusal),
            };
            let (reply, receiver) = reply_channel();

            if !house.tell(
                window,
                News::Told(Box::new(ToldOrder::Split {
                    pane: pane.map(PaneId::from_raw),
                    side: side_of(side),
                    folder,
                    execute,
                    reply,
                })),
            ) {
                return Answer::Refused(Refusal::WindowClosed);
            }

            match receiver.recv_until(deadline) {
                Recv::Ready(Ok(opened)) => Answer::Opened(opened),
                Recv::Ready(Err(refusal)) => Answer::Refused(refusal),
                Recv::Closed | Recv::TimedOut => Answer::Refused(Refusal::WindowClosed),
            }
        }

        Ask::Focus { target, token } => {
            let window = match house.window_for(target) {
                Ok(window) => window,
                Err(refusal) => return Answer::Refused(refusal),
            };
            let (reply, receiver) = reply_channel();

            if !house.tell(
                window,
                News::Told(Box::new(ToldOrder::Focus {
                    target,
                    token,
                    reply,
                })),
            ) {
                return Answer::Refused(Refusal::WindowClosed);
            }

            match receiver.recv_until(deadline) {
                Recv::Ready(Ok(())) => Answer::Done,
                Recv::Ready(Err(refusal)) => Answer::Refused(refusal),
                Recv::Closed | Recv::TimedOut => Answer::Refused(Refusal::WindowClosed),
            }
        }

        Ask::Send { pane, text, enter } => {
            let target = pane.map_or(Target::Default, Target::Pane);
            let window = match house.window_for(target) {
                Ok(window) => window,
                Err(refusal) => return Answer::Refused(refusal),
            };
            let (reply, receiver) = reply_channel();

            if !house.tell(
                window,
                News::Told(Box::new(ToldOrder::Send {
                    pane: pane.map(PaneId::from_raw),
                    text,
                    enter,
                    reply,
                })),
            ) {
                return Answer::Refused(Refusal::WindowClosed);
            }

            match receiver.recv_until(deadline) {
                Recv::Ready(Ok(())) => Answer::Done,
                Recv::Ready(Err(refusal)) => Answer::Refused(refusal),
                Recv::Closed | Recv::TimedOut => Answer::Refused(Refusal::WindowClosed),
            }
        }
    }
}

fn dispatch_list(house: &Arc<House>, deadline: Instant) -> Answer {
    let windows: Vec<WindowId> = house.open_windows();
    let mut receivers = Vec::with_capacity(windows.len());

    for id in windows {
        let (reply, receiver) = reply_channel();

        if house.tell(id, News::Told(Box::new(ToldOrder::List { reply }))) {
            receivers.push(receiver);
        }
    }

    let mut listed = Vec::with_capacity(receivers.len());

    for receiver in receivers {
        match receiver.recv_until(deadline) {
            Recv::Ready(window) => listed.push(window),
            Recv::Closed => {}
            Recv::TimedOut => return Answer::Refused(Refusal::WindowClosed),
        }
    }

    listed.sort_by_key(|window| window.id);
    Answer::Listed(listed)
}

const fn side_of(side: SplitSide) -> Side {
    match side {
        SplitSide::Left => Side::Left,
        SplitSide::Right => Side::Right,
        SplitSide::Up => Side::Above,
        SplitSide::Down => Side::Below,
    }
}

struct Encoder {
    bytes: Vec<u8>,
}

impl Encoder {
    fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    fn bool(&mut self, value: bool) {
        self.u8(u8::from(value));
    }

    fn u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn i32(&mut self, value: i32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn bytes(&mut self, data: &[u8]) {
        self.u32(data.len() as u32);
        self.bytes.extend_from_slice(data);
    }

    fn str(&mut self, text: &str) {
        self.bytes(text.as_bytes());
    }

    fn opt_str(&mut self, text: Option<&str>) {
        match text {
            Some(text) => {
                self.u8(1);
                self.str(text);
            }

            None => self.u8(0),
        }
    }

    fn opt_path(&mut self, path: Option<&Path>) {
        match path {
            Some(path) => {
                self.u8(1);
                self.bytes(path.as_os_str().as_bytes());
            }

            None => self.u8(0),
        }
    }

    fn opt_u64(&mut self, value: Option<u64>) {
        match value {
            Some(value) => {
                self.u8(1);
                self.u64(value);
            }

            None => self.u8(0),
        }
    }

    fn opt_i32(&mut self, value: Option<i32>) {
        match value {
            Some(value) => {
                self.u8(1);
                self.i32(value);
            }

            None => self.u8(0),
        }
    }

    fn target(&mut self, target: Target) {
        match target {
            Target::Default => self.u8(0),

            Target::Window(id) => {
                self.u8(1);
                self.u64(id);
            }

            Target::Tab(id) => {
                self.u8(2);
                self.u64(id);
            }

            Target::Pane(id) => {
                self.u8(3);
                self.u64(id);
            }
        }
    }

    fn execute(&mut self, execute: &[OsString]) {
        self.u32(execute.len() as u32);

        for argument in execute {
            self.bytes(argument.as_bytes());
        }
    }
}

struct Decoder<'a> {
    left: &'a [u8],
}

impl<'a> Decoder<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { left: bytes }
    }

    fn is_empty(&self) -> bool {
        self.left.is_empty()
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        if self.left.len() < count {
            return None;
        }

        let (head, tail) = self.left.split_at(count);

        self.left = tail;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn bool(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn u32(&mut self) -> Option<u32> {
        let bytes: [u8; 4] = self.take(4)?.try_into().ok()?;

        Some(u32::from_le_bytes(bytes))
    }

    fn i32(&mut self) -> Option<i32> {
        let bytes: [u8; 4] = self.take(4)?.try_into().ok()?;

        Some(i32::from_le_bytes(bytes))
    }

    fn u64(&mut self) -> Option<u64> {
        let bytes: [u8; 8] = self.take(8)?.try_into().ok()?;

        Some(u64::from_le_bytes(bytes))
    }

    fn count(&mut self) -> Option<usize> {
        let count = usize::try_from(self.u32()?).ok()?;

        (count <= MOST_ITEMS).then_some(count)
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let length = usize::try_from(self.u32()?).ok()?;

        self.take(length)
    }

    fn string(&mut self) -> Option<String> {
        let bytes = self.bytes()?;

        std::str::from_utf8(bytes).ok().map(str::to_owned)
    }

    fn opt_string(&mut self) -> Option<Option<String>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(self.string()?)),
            _ => None,
        }
    }

    fn opt_path(&mut self) -> Option<Option<PathBuf>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(PathBuf::from(OsStr::from_bytes(self.bytes()?)))),
            _ => None,
        }
    }

    fn opt_u64(&mut self) -> Option<Option<u64>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(self.u64()?)),
            _ => None,
        }
    }

    fn opt_i32(&mut self) -> Option<Option<i32>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(self.i32()?)),
            _ => None,
        }
    }

    fn target(&mut self) -> Option<Target> {
        match self.u8()? {
            0 => Some(Target::Default),
            1 => Some(Target::Window(self.u64()?)),
            2 => Some(Target::Tab(self.u64()?)),
            3 => Some(Target::Pane(self.u64()?)),
            _ => None,
        }
    }

    fn execute(&mut self) -> Option<Vec<OsString>> {
        let count = self.count()?;
        let mut items = Vec::with_capacity(count);

        for _ in 0..count {
            items.push(OsString::from_vec(self.bytes()?.to_vec()));
        }

        Some(items)
    }
}

impl Ask {
    pub fn written(&self) -> Vec<u8> {
        let mut out = Encoder::new();

        match self {
            Self::List => out.u8(1),

            Self::OpenTab {
                target,
                folder,
                execute,
            } => {
                out.u8(2);
                out.target(*target);
                out.opt_path(folder.as_deref());
                out.execute(execute);
            }

            Self::Split {
                pane,
                side,
                folder,
                execute,
            } => {
                out.u8(3);
                out.opt_u64(*pane);
                out.u8(match side {
                    SplitSide::Left => 0,
                    SplitSide::Right => 1,
                    SplitSide::Up => 2,
                    SplitSide::Down => 3,
                });
                out.opt_path(folder.as_deref());
                out.execute(execute);
            }

            Self::Focus { target, token } => {
                out.u8(4);
                out.target(*target);
                out.opt_str(token.as_deref());
            }

            Self::Send { pane, text, enter } => {
                out.u8(5);
                out.opt_u64(*pane);
                out.bool(*enter);
                out.str(text);
            }
        }

        out.bytes
    }

    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut input = Decoder::new(bytes);

        let ask = match input.u8()? {
            1 => Self::List,

            2 => Self::OpenTab {
                target: input.target()?,
                folder: input.opt_path()?,
                execute: input.execute()?,
            },

            3 => {
                let pane = input.opt_u64()?;
                let side = match input.u8()? {
                    0 => SplitSide::Left,
                    1 => SplitSide::Right,
                    2 => SplitSide::Up,
                    3 => SplitSide::Down,
                    _ => return None,
                };
                let folder = input.opt_path()?;
                let execute = input.execute()?;

                Self::Split {
                    pane,
                    side,
                    folder,
                    execute,
                }
            }

            4 => Self::Focus {
                target: input.target()?,
                token: input.opt_string()?,
            },

            5 => {
                let pane = input.opt_u64()?;
                let enter = input.bool()?;
                let text = input.string()?;

                Self::Send { pane, text, enter }
            }

            _ => return None,
        };

        input.is_empty().then_some(ask)
    }
}

impl Answer {
    pub fn written(&self) -> Vec<u8> {
        let mut out = Encoder::new();

        match self {
            Self::Listed(windows) => {
                out.u8(1);
                out.u32(windows.len() as u32);

                for window in windows {
                    out.u64(window.id);
                    out.bool(window.focused);
                    out.u32(window.tabs.len() as u32);

                    for tab in &window.tabs {
                        out.u64(tab.id);
                        out.str(&tab.title);
                        out.bool(tab.focused);
                        out.u32(tab.panes.len() as u32);

                        for pane in &tab.panes {
                            out.u64(pane.id);
                            out.str(&pane.title);
                            out.opt_str(pane.folder.as_deref());
                            out.opt_str(pane.host.as_deref());
                            out.bool(pane.focused);
                        }
                    }
                }
            }

            Self::Opened(opened) => {
                out.u8(2);
                out.u64(opened.window);
                out.u64(opened.tab);
                out.u64(opened.pane);
            }

            Self::Done => out.u8(3),

            Self::Refused(refusal) => {
                out.u8(4);
                encode_refusal(&mut out, refusal);
            }
        }

        out.bytes
    }

    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut input = Decoder::new(bytes);

        let answer = match input.u8()? {
            1 => {
                let window_count = input.count()?;
                let mut windows = Vec::with_capacity(window_count);

                for _ in 0..window_count {
                    let id = input.u64()?;
                    let focused = input.bool()?;
                    let tab_count = input.count()?;
                    let mut tabs = Vec::with_capacity(tab_count);

                    for _ in 0..tab_count {
                        let tab_id = input.u64()?;
                        let title = input.string()?;
                        let tab_focused = input.bool()?;
                        let pane_count = input.count()?;
                        let mut panes = Vec::with_capacity(pane_count);

                        for _ in 0..pane_count {
                            panes.push(PaneListing {
                                id: input.u64()?,
                                title: input.string()?,
                                folder: input.opt_string()?,
                                host: input.opt_string()?,
                                focused: input.bool()?,
                            });
                        }

                        tabs.push(TabListing {
                            id: tab_id,
                            title,
                            focused: tab_focused,
                            panes,
                        });
                    }

                    windows.push(WindowListing { id, focused, tabs });
                }

                Self::Listed(windows)
            }

            2 => Self::Opened(Opened {
                window: input.u64()?,
                tab: input.u64()?,
                pane: input.u64()?,
            }),

            3 => Self::Done,
            4 => Self::Refused(decode_refusal(&mut input)?),
            _ => return None,
        };

        input.is_empty().then_some(answer)
    }
}

fn encode_refusal(out: &mut Encoder, refusal: &Refusal) {
    match refusal {
        Refusal::FromInside => out.u8(1),
        Refusal::UnknownOrigin => out.u8(2),
        Refusal::NoWindowOpen => out.u8(3),

        Refusal::NoSuchWindow { id } => {
            out.u8(4);
            out.u64(*id);
        }

        Refusal::NoSuchTab { id } => {
            out.u8(5);
            out.u64(*id);
        }

        Refusal::NoSuchPane { id } => {
            out.u8(6);
            out.u64(*id);
        }

        Refusal::PaneEnded { id } => {
            out.u8(7);
            out.u64(*id);
        }

        Refusal::NoRoomToSplit => out.u8(8),
        Refusal::HidesInput => out.u8(9),
        Refusal::AsksForPassword => out.u8(10),

        Refusal::ProductionHost { host } => {
            out.u8(11);
            out.str(host);
        }

        Refusal::WouldRunWithoutEnter => out.u8(12),

        Refusal::NotAFolder { path } => {
            out.u8(13);
            out.bytes(path.as_os_str().as_bytes());
        }

        Refusal::CouldNotStart { program, code } => {
            out.u8(14);
            out.bytes(program.as_os_str().as_bytes());
            out.opt_i32(*code);
        }

        Refusal::WindowClosed => out.u8(15),
        Refusal::TooManyPeers => out.u8(16),
    }
}

fn decode_refusal(input: &mut Decoder<'_>) -> Option<Refusal> {
    Some(match input.u8()? {
        1 => Refusal::FromInside,
        2 => Refusal::UnknownOrigin,
        3 => Refusal::NoWindowOpen,
        4 => Refusal::NoSuchWindow { id: input.u64()? },
        5 => Refusal::NoSuchTab { id: input.u64()? },
        6 => Refusal::NoSuchPane { id: input.u64()? },
        7 => Refusal::PaneEnded { id: input.u64()? },
        8 => Refusal::NoRoomToSplit,
        9 => Refusal::HidesInput,
        10 => Refusal::AsksForPassword,
        11 => Refusal::ProductionHost {
            host: input.string()?,
        },
        12 => Refusal::WouldRunWithoutEnter,
        13 => Refusal::NotAFolder {
            path: PathBuf::from(OsStr::from_bytes(input.bytes()?)),
        },
        14 => Refusal::CouldNotStart {
            program: PathBuf::from(OsStr::from_bytes(input.bytes()?)),
            code: input.opt_i32()?,
        },
        15 => Refusal::WindowClosed,
        16 => Refusal::TooManyPeers,
        _ => return None,
    })
}

pub fn format_listing(windows: &[WindowListing]) -> String {
    let mut out = String::new();

    for window in windows {
        let mark = if window.focused { " *" } else { "" };

        let _ = writeln!(out, "window {}{mark}", window.id);

        for tab in &window.tabs {
            let mark = if tab.focused { "*" } else { " " };

            let _ = writeln!(out, "  tab {} {mark}  {}", tab.id, harmless(&tab.title));

            for pane in &tab.panes {
                let mark = if pane.focused { "*" } else { " " };

                let _ = write!(
                    out,
                    "    pane {} {mark}  {}",
                    pane.id,
                    harmless(&pane.title)
                );

                if let Some(folder) = &pane.folder {
                    let _ = write!(out, "  {}", harmless(folder));
                }

                if let Some(host) = &pane.host {
                    let _ = write!(out, "  [{}]", harmless(host));
                }

                out.push('\n');
            }
        }
    }

    out
}

fn harmless(text: &str) -> String {
    text.replace(char::is_control, "\u{fffd}")
}

pub fn format_listing_json(windows: &[WindowListing]) -> String {
    let mut out = String::from("{\"windows\":[");

    for (window_index, window) in windows.iter().enumerate() {
        if window_index > 0 {
            out.push(',');
        }

        let _ = write!(
            out,
            "{{\"id\":{},\"focused\":{},\"tabs\":[",
            window.id, window.focused
        );

        for (tab_index, tab) in window.tabs.iter().enumerate() {
            if tab_index > 0 {
                out.push(',');
            }

            let _ = write!(out, "{{\"id\":{},\"title\":", tab.id);

            push_json_string(&mut out, &tab.title);

            let _ = write!(out, ",\"focused\":{},\"panes\":[", tab.focused);

            for (pane_index, pane) in tab.panes.iter().enumerate() {
                if pane_index > 0 {
                    out.push(',');
                }

                let _ = write!(out, "{{\"id\":{},\"title\":", pane.id);

                push_json_string(&mut out, &pane.title);
                out.push_str(",\"folder\":");
                push_json_opt_string(&mut out, pane.folder.as_deref());
                out.push_str(",\"host\":");
                push_json_opt_string(&mut out, pane.host.as_deref());

                let _ = write!(out, ",\"focused\":{}}}", pane.focused);
            }

            out.push_str("]}");
        }

        out.push_str("]}");
    }

    out.push_str("]}\n");
    out
}

fn push_json_opt_string(out: &mut String, value: Option<&str>) {
    match value {
        Some(text) => push_json_string(out, text),
        None => out.push_str("null"),
    }
}

fn push_json_string(out: &mut String, value: &str) {
    out.push('"');

    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),

            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }

            c => out.push(c),
        }
    }

    out.push('"');
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Cursor, Write},
        os::unix::net::UnixStream,
        path::PathBuf,
        thread,
    };

    use super::{
        Answer, Ask, FrameError, KIND_ANSWER, KIND_ASK, KIND_WRONG_VERSION, MOST_CONTROL_BYTES,
        Opened, PROTOCOL_VERSION, PaneListing, Refusal, TabListing, Target, WindowListing,
        ask_over, format_listing, format_listing_json, read_body, read_header, write_frame,
        write_frame_version,
    };
    use crate::{cli::SplitSide, error::Error};

    fn sample_asks() -> Vec<Ask> {
        vec![
            Ask::List,
            Ask::OpenTab {
                target: Target::Default,
                folder: None,
                execute: Vec::new(),
            },
            Ask::OpenTab {
                target: Target::Window(4),
                folder: Some(PathBuf::from("/tmp/a folder")),
                execute: vec!["sh".into(), "-c".into(), "echo hi".into()],
            },
            Ask::OpenTab {
                target: Target::Tab(9),
                folder: None,
                execute: Vec::new(),
            },
            Ask::OpenTab {
                target: Target::Pane(12),
                folder: None,
                execute: Vec::new(),
            },
            Ask::Split {
                pane: Some(7),
                side: SplitSide::Down,
                folder: Some(PathBuf::from("/var/tmp")),
                execute: vec!["ls".into()],
            },
            Ask::Focus {
                target: Target::Tab(3),
                token: Some("tok-1".to_owned()),
            },
            Ask::Send {
                pane: Some(2),
                text: "echo one\necho two".to_owned(),
                enter: true,
            },
        ]
    }

    fn sample_answers() -> Vec<Answer> {
        vec![
            Answer::Listed(vec![WindowListing {
                id: 1,
                focused: true,
                tabs: vec![TabListing {
                    id: 2,
                    title: "work".to_owned(),
                    focused: true,
                    panes: vec![PaneListing {
                        id: 3,
                        title: "sh".to_owned(),
                        folder: Some("/home/me".to_owned()),
                        host: Some("prod-1".to_owned()),
                        focused: true,
                    }],
                }],
            }]),
            Answer::Opened(Opened {
                window: 1,
                tab: 2,
                pane: 3,
            }),
            Answer::Done,
            Answer::Refused(Refusal::FromInside),
            Answer::Refused(Refusal::UnknownOrigin),
            Answer::Refused(Refusal::NoWindowOpen),
            Answer::Refused(Refusal::NoSuchWindow { id: 5 }),
            Answer::Refused(Refusal::NoSuchTab { id: 6 }),
            Answer::Refused(Refusal::NoSuchPane { id: 7 }),
            Answer::Refused(Refusal::PaneEnded { id: 8 }),
            Answer::Refused(Refusal::NoRoomToSplit),
            Answer::Refused(Refusal::HidesInput),
            Answer::Refused(Refusal::AsksForPassword),
            Answer::Refused(Refusal::ProductionHost {
                host: "prod-1".to_owned(),
            }),
            Answer::Refused(Refusal::WouldRunWithoutEnter),
            Answer::Refused(Refusal::NotAFolder {
                path: PathBuf::from("/no/such/dir"),
            }),
            Answer::Refused(Refusal::CouldNotStart {
                program: PathBuf::from("/no/prog"),
                code: Some(2),
            }),
            Answer::Refused(Refusal::WindowClosed),
            Answer::Refused(Refusal::TooManyPeers),
        ]
    }

    #[test]
    fn every_ask_and_answer_round_trips_and_rejects_truncation() {
        for ask in sample_asks() {
            let written = ask.written();

            assert_eq!(Ask::read(&written), Some(ask.clone()));

            for cut in 0..written.len() {
                assert_ne!(Ask::read(&written[..cut]), Some(ask.clone()), "{cut}");
            }
        }

        for answer in sample_answers() {
            let written = answer.written();

            assert_eq!(Answer::read(&written), Some(answer.clone()));

            for cut in 0..written.len() {
                assert_ne!(Answer::read(&written[..cut]), Some(answer.clone()), "{cut}");
            }
        }
    }

    #[test]
    fn frames_refuse_bodies_longer_than_the_bound_and_bad_magic() {
        let mut oversized = Vec::new();

        write_frame(&mut oversized, KIND_ASK, &[]).unwrap();

        let huge = (MOST_CONTROL_BYTES as u32 + 1).to_le_bytes();

        oversized[8..12].copy_from_slice(&huge);

        let mut cursor = Cursor::new(oversized);

        let header = read_header(&mut cursor).unwrap();

        assert!(matches!(
            read_body(&mut cursor, header.length, MOST_CONTROL_BYTES),
            Err(FrameError::TooLong)
        ));

        let mut bad_magic = Cursor::new(b"NOPE\x02\x00\x01\x00\x00\x00\x00\x00".to_vec());

        assert!(matches!(
            read_header(&mut bad_magic),
            Err(FrameError::BadMagic)
        ));
    }

    #[test]
    fn a_request_or_answer_too_long_is_refused_without_hanging() {
        let (mut client, _server) = UnixStream::pair().unwrap();
        let huge = Ask::Send {
            pane: None,
            text: "a".repeat(MOST_CONTROL_BYTES + 1),
            enter: false,
        };

        assert!(matches!(
            ask_over(&mut client, &huge),
            Err(Error::RequestTooLong)
        ));

        let (mut client, mut server) = UnixStream::pair().unwrap();
        let peer = thread::spawn(move || {
            let header = read_header(&mut server).unwrap();
            let _ = read_body(&mut server, header.length, MOST_CONTROL_BYTES).unwrap();
            let mut reply = Vec::new();

            write_frame(&mut reply, KIND_ANSWER, &[]).unwrap();

            let huge = (MOST_CONTROL_BYTES as u32 + 1).to_le_bytes();

            reply[8..12].copy_from_slice(&huge);
            server.write_all(&reply).unwrap();
        });

        assert!(matches!(
            ask_over(&mut client, &Ask::List),
            Err(Error::AnswerTooLong)
        ));

        peer.join().unwrap();
    }

    #[test]
    fn another_protocol_version_or_older_server_returns_a_clear_error() {
        for other_version in [PROTOCOL_VERSION - 1, PROTOCOL_VERSION + 1] {
            let (mut client, mut server) = UnixStream::pair().unwrap();
            let peer = thread::spawn(move || {
                let header = read_header(&mut server).unwrap();
                let _ = read_body(&mut server, header.length, MOST_CONTROL_BYTES).unwrap();

                write_frame_version(&mut server, other_version, KIND_WRONG_VERSION, &[]).unwrap();
            });

            assert!(matches!(
                ask_over(&mut client, &Ask::List),
                Err(Error::WrongProtocolVersion { ours, theirs })
                    if ours == PROTOCOL_VERSION && theirs == other_version
            ));

            peer.join().unwrap();
        }

        let (mut client, mut server) = UnixStream::pair().unwrap();
        let peer = thread::spawn(move || {
            let header = read_header(&mut server).unwrap();
            let _ = read_body(&mut server, header.length, MOST_CONTROL_BYTES).unwrap();

            server.write_all(b"welcome").unwrap();
        });

        assert!(matches!(
            ask_over(&mut client, &Ask::List),
            Err(Error::BadAnswer)
        ));

        peer.join().unwrap();
    }

    #[test]
    fn what_a_folder_is_named_reaches_no_terminal_as_a_sequence() {
        let windows = [WindowListing {
            id: 1,
            focused: true,
            tabs: vec![TabListing {
                id: 1,
                title: "a\u{1b}]0;b\u{7}".to_owned(),
                focused: true,
                panes: vec![PaneListing {
                    id: 1,
                    title: "c\u{9b}2J".to_owned(),
                    folder: Some("/tmp/\u{1b}[2J\nwindow 9".to_owned()),
                    host: Some("h\u{7f}".to_owned()),
                    focused: true,
                }],
            }],
        }];

        let text = format_listing(&windows);
        let json = format_listing_json(&windows);

        assert_eq!(text.lines().count(), 3);
        assert!(!text.replace('\n', "").contains(char::is_control));
        assert!(!json.trim_end().contains(char::is_control));
        assert!(json.contains("c\\u009b2J"));
    }

    #[test]
    fn listing_formats_as_readable_text_and_valid_json() {
        let windows = vec![WindowListing {
            id: 1,
            focused: true,
            tabs: vec![TabListing {
                id: 2,
                title: "a \"quoted\" \\ tab\n".to_owned(),
                focused: true,
                panes: vec![PaneListing {
                    id: 3,
                    title: "sh".to_owned(),
                    folder: Some("/tmp/x".to_owned()),
                    host: None,
                    focused: true,
                }],
            }],
        }];

        let text = format_listing(&windows);
        let json = format_listing_json(&windows);

        assert!(text.contains("window 1 *\n"));
        assert!(text.contains("  tab 2 *  "));
        assert!(text.contains("    pane 3 *  sh  /tmp/x\n"));
        assert_eq!(
            json,
            "{\"windows\":[{\"id\":1,\"focused\":true,\"tabs\":[{\"id\":2,\"title\":\"a \\\"quoted\\\" \\\\ tab\\n\",\"focused\":true,\"panes\":[{\"id\":3,\"title\":\"sh\",\"folder\":\"/tmp/x\",\"host\":null,\"focused\":true}]}]}]}\n"
        );
    }
}
