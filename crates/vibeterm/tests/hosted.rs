use std::{
    env, fs,
    os::unix::{fs::DirBuilderExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process_group};

use crate::hands::{Frame, Hands};

const BUS: &str = "dbus-run-session";
const BUS_DAEMON: &str = "dbus-daemon";
const COMPOSITOR: &str = "kwin_wayland";
const SOCKET: &str = "wayland-hosted";
const BUS_SOCKET: &str = "bus";
const PATIENCE: Duration = Duration::from_secs(40);
const SETTINGS: &str = r#"
[window]
design = "beside"
columns = 70
lines = 16

[terminal]
shell = "/bin/sh"

[cursor]
blink = false
"#;

struct Kept {
    folder: PathBuf,
    bus: Option<Child>,
    bus_address: Option<String>,
    compositor: Option<Child>,
    terminal: Option<Child>,
}

pub struct Hosted {
    pub hands: Hands,
    kept: Kept,
}

impl Hosted {
    pub fn running(program: &str) -> Option<Self> {
        Self::running_with(&[], program)
    }

    pub fn running_with(arguments: &[&str], program: &str) -> Option<Self> {
        let mut hosted = Self::empty()?;
        let mut whole = arguments.to_vec();

        whole.extend(["-e", "/bin/sh", "-c", program]);
        hosted.open(&whole);
        Some(hosted)
    }

    pub fn with_a_shell() -> Option<Self> {
        let mut hosted = Self::empty()?;

        hosted.open(&[]);
        Some(hosted)
    }

    pub fn with_a_desktop() -> Option<Self> {
        let is_required =
            env::var_os("VIBETERM_WINDOW_TESTS").is_some_and(|said| said == "required");

        if !is_installed(BUS_DAEMON) && !is_required {
            return None;
        }

        let mut hosted = Self::empty()?;

        hosted.start_desktop_bus();
        hosted.open(&[]);
        Some(hosted)
    }

    pub fn with_restore(restore: bool) -> Option<Self> {
        let mut hosted = Self::empty()?;
        let settings = SETTINGS.replace("lines = 16", &format!("lines = 16\nrestore = {restore}"));

        fs::write(hosted.path("vibeterm/config.toml"), settings).unwrap();
        hosted.open(&[]);
        Some(hosted)
    }

    pub fn restart(&mut self, arguments: &[&str]) {
        self.open(arguments);
    }

    pub fn state_files(&self) -> Vec<PathBuf> {
        fs::read_dir(self.path("state/vibeterm"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .collect()
    }

    pub fn with_the_shell(shell: &str) -> Option<Self> {
        let mut hosted = Self::empty()?;
        let settings = SETTINGS.replace("/bin/sh", shell);

        fs::write(hosted.path("vibeterm/config.toml"), settings).unwrap();
        hosted.open(&[]);
        Some(hosted)
    }

    pub fn with_settings(extra_settings: &str) -> Option<Self> {
        let mut hosted = Self::empty()?;
        let settings = format!("{SETTINGS}\n{extra_settings}\n");

        fs::write(hosted.path("vibeterm/config.toml"), settings).unwrap();
        hosted.open(&[]);
        Some(hosted)
    }

    pub fn with_window_settings_and(
        window_settings: &str,
        arguments: &[&str],
        program: &str,
    ) -> Option<Self> {
        let mut hosted = Self::empty()?;
        let settings = SETTINGS.replace("[window]", &format!("[window]\n{window_settings}"));
        let mut whole = arguments.to_vec();

        whole.extend(["-e", "/bin/sh", "-c", program]);
        fs::write(hosted.path("vibeterm/config.toml"), settings).unwrap();
        hosted.open(&whole);
        Some(hosted)
    }

    pub fn with_window_settings(window_settings: &str) -> Option<Self> {
        let mut hosted = Self::empty()?;
        let settings = SETTINGS.replace("[window]", &format!("[window]\n{window_settings}"));

        fs::write(hosted.path("vibeterm/config.toml"), settings).unwrap();
        hosted.open(&[]);
        Some(hosted)
    }

    pub fn with_terminal_settings(terminal_settings: &str) -> Option<Self> {
        let mut hosted = Self::empty()?;
        let settings = SETTINGS.replace(
            "shell = \"/bin/sh\"",
            &format!("shell = \"/bin/sh\"\n{terminal_settings}"),
        );

        fs::write(hosted.path("vibeterm/config.toml"), settings).unwrap();
        hosted.open(&[]);
        Some(hosted)
    }

    pub fn running_with_terminal_settings(terminal_settings: &str, program: &str) -> Option<Self> {
        let mut hosted = Self::empty()?;
        let settings = SETTINGS.replace(
            "shell = \"/bin/sh\"",
            &format!("shell = \"/bin/sh\"\n{terminal_settings}"),
        );

        fs::write(hosted.path("vibeterm/config.toml"), settings).unwrap();
        hosted.open(&["-e", "/bin/sh", "-c", program]);
        Some(hosted)
    }

    pub fn with_editor(extra_settings: &str, editor: &Path) -> Option<Self> {
        let mut hosted = Self::empty()?;
        let settings = format!("{SETTINGS}\n{extra_settings}\n");

        fs::write(hosted.path("vibeterm/config.toml"), settings).unwrap();
        hosted.open_with_env(&[], &[("VISUAL", ""), ("EDITOR", editor.to_str().unwrap())]);
        Some(hosted)
    }

    fn empty() -> Option<Self> {
        let is_required =
            env::var_os("VIBETERM_WINDOW_TESTS").is_some_and(|said| said == "required");
        let is_there = [BUS, COMPOSITOR]
            .iter()
            .all(|program| is_installed(program));

        if !is_there && !is_required {
            return None;
        }

        let folder = env::temp_dir().join(format!("vibeterm-hosted-{}", std::process::id()));
        let mut private = fs::DirBuilder::new();

        private.mode(0o700).create(&folder).unwrap();

        let mut kept = Kept {
            folder: folder.clone(),
            bus: None,
            bus_address: None,
            compositor: None,
            terminal: None,
        };

        fs::create_dir(folder.join("vibeterm")).unwrap();
        fs::write(folder.join("vibeterm/config.toml"), SETTINGS).unwrap();

        let compositor = kept.compositor.insert(
            within(&folder, Command::new(BUS))
                .args(["--", COMPOSITOR])
                .args(["--virtual", "--width", "1200", "--height", "800"])
                .args(["--no-lockscreen", "--socket", SOCKET])
                .env("KWIN_WAYLAND_NO_PERMISSION_CHECKS", "1")
                .stderr(fs::File::create(folder.join("compositor.log")).unwrap())
                .spawn()
                .unwrap(),
        );
        let socket = folder.join(SOCKET);

        let hands = soon(|| {
            assert!(compositor.try_wait().unwrap().is_none());
            Hands::laid_on(&socket)
        });

        Some(Self { hands, kept })
    }

    fn start_desktop_bus(&mut self) {
        let socket = self.path(BUS_SOCKET);
        let address = format!("unix:path={}", socket.display());
        let config_path = self.path("bus.conf");
        let config = format!(
            "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\" \
             \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
             <busconfig>\n\
               <type>session</type>\n\
               <listen>{address}</listen>\n\
               <auth>EXTERNAL</auth>\n\
               <policy context=\"default\">\n\
                 <allow send_destination=\"*\" eavesdrop=\"true\"/>\n\
                 <allow eavesdrop=\"true\"/>\n\
                 <allow own=\"*\"/>\n\
               </policy>\n\
             </busconfig>\n"
        );

        fs::write(&config_path, config).unwrap();

        let bus = self.kept.bus.insert(
            within(&self.kept.folder, Command::new(BUS_DAEMON))
                .arg(format!("--config-file={}", config_path.display()))
                .args(["--nofork", "--nopidfile"])
                .stderr(fs::File::create(self.path("bus.log")).unwrap())
                .spawn()
                .unwrap(),
        );

        soon(|| {
            assert!(bus.try_wait().unwrap().is_none());
            socket.exists().then_some(())
        });

        self.kept.bus_address = Some(address);
    }

    #[track_caller]
    fn open(&mut self, arguments: &[&str]) {
        self.open_with_env(arguments, &[]);
    }

    #[track_caller]
    fn open_with_env(&mut self, arguments: &[&str], extra_env: &[(&str, &str)]) {
        let mut command = within(
            &self.kept.folder,
            Command::new(env!("CARGO_BIN_EXE_vibeterm")),
        );

        command
            .args(arguments)
            .env("WAYLAND_DISPLAY", SOCKET)
            .env("OUT", &self.kept.folder)
            .stderr(fs::File::create(self.path("terminal.log")).unwrap());

        if let Some(address) = &self.kept.bus_address {
            command.env("DBUS_SESSION_BUS_ADDRESS", address);
        }

        for (name, value) in extra_env {
            command.env(name, value);
        }

        let started = command.spawn().unwrap();

        self.kept.terminal = Some(started);
        self.wait_for_windows(1);
    }

    pub fn terminal_pid(&self) -> u32 {
        self.kept.terminal.as_ref().unwrap().id()
    }

    pub fn bus_address(&self) -> Option<&str> {
        self.kept.bus_address.as_deref()
    }

    pub fn launched_beside(&self, arguments: &[&str]) -> Output {
        within(
            &self.kept.folder,
            Command::new(env!("CARGO_BIN_EXE_vibeterm")),
        )
        .args(arguments)
        .env("WAYLAND_DISPLAY", SOCKET)
        .env("OUT", &self.kept.folder)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap()
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.kept.folder.join(name)
    }

    #[track_caller]
    pub fn wait_for_windows(&mut self, count: usize) -> Vec<Frame> {
        soon(|| {
            let frames = self.hands.frames();

            assert!(
                self.kept
                    .terminal
                    .as_mut()
                    .unwrap()
                    .try_wait()
                    .unwrap()
                    .is_none()
            );

            let are_there = frames.len() == count && frames.iter().all(|frame| frame.width > 0);

            (are_there && self.hands.has_an_active_window()).then_some(frames)
        })
    }

    #[track_caller]
    pub fn wait_for(&self, name: &str, is_right: impl Fn(&str) -> bool) -> String {
        let path = self.path(name);

        soon(|| {
            let bytes = fs::read(&path).unwrap_or_default();

            Some(String::from_utf8_lossy(&bytes).into_owned()).filter(|text| is_right(text))
        })
    }

    #[track_caller]
    pub fn socket(&self) -> PathBuf {
        self.path(SOCKET)
    }

    pub fn wait_for_the_end(&mut self) -> bool {
        let terminal = self.kept.terminal.as_mut().unwrap();

        soon(|| terminal.try_wait().unwrap()).success()
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        for child in self
            .terminal
            .iter_mut()
            .chain(&mut self.compositor)
            .chain(&mut self.bus)
        {
            let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
            let _ = child.wait();
        }

        if thread::panicking() {
            for log in ["bus.log", "compositor.log", "terminal.log"] {
                eprintln!(
                    "{}",
                    fs::read_to_string(self.folder.join(log)).unwrap_or_default()
                );
            }
        }

        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn is_installed(program: &str) -> bool {
    env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|folder| folder.join(program).is_file()))
}

fn within(folder: &Path, mut command: Command) -> Command {
    for forgotten in [
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "WAYLAND_SOCKET",
        "ENV",
        "VIBETERM_INSIDE",
    ] {
        command.env_remove(forgotten);
    }

    for kept_in in [
        "HOME",
        "XDG_CACHE_HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_RUNTIME_DIR",
    ] {
        command.env(kept_in, folder);
    }

    command
        .current_dir(folder)
        .env("XDG_STATE_HOME", folder.join("state"))
        .env("HISTFILE", "/dev/null")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/dev/null")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .process_group(0);
    command
}

#[track_caller]
pub fn soon<T>(mut told: impl FnMut() -> Option<T>) -> T {
    let begun = Instant::now();

    loop {
        if let Some(told) = told() {
            return told;
        }

        assert!(begun.elapsed() < PATIENCE, "waited for too long");

        thread::sleep(Duration::from_millis(20));
    }
}
