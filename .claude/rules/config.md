---
paths:
  - "crates/vibeterm-config/**"
  - "crates/vibeterm-theme/**"
  - "crates/vibeterm/**"
---

# Settings and themes

- **`$XDG_CONFIG_HOME/vibeterm/config.toml`**, else under `~/.config`; `--config` names another file, and
  the themes stay where they are. A file never written is the defaults.
- **Every key may be left out.** Keys are kebab-case. A value nothing could use is refused, by a type of
  its own where it has a range (`FontSize`).
- **The file has a `version`**, 1 where it says none. A change of shape is a step added to `MIGRATIONS`,
  with a test of the older file, and the steps already there are never edited. A file of a newer version
  is refused by `FromANewerVibeterm`, untouched.
- **The version goes up only for a change that needs a step.** A new key with a default is no such change.
- **A theme is a TOML file named by its file name**, in `themes/` beside the settings. One of the same name
  stands in for one shipped. A broken one is passed over with a warning, and the others load.
- **A theme says six colours and the sixteen named ones.** The 240 above them are xterm's, as programs
  count on. The shipped themes are such files too (`crates/vibeterm-theme/themes`), read by the same code.
- **One window may be told settings of its own** (`Overrides`, `-o`): dotted keys whose values are read as TOML, else as
  text, laid over the table of the file before it is read, and over it again at each save (`Loaded::under`). Nothing of
  them is written. The process that was started refuses an unknown key or a value not taken before it asks the one that
  holds the windows, and, without `--alone`, what belongs to the process (`OF_THE_PROCESS`). A window opened from such a
  window has none of them, a tab that comes in takes those of the window it came to (`set_the_terminals`), and saved
  windows keep none.
- **A new window begins as `start` or the command line says** (`Start`), a restored one as it was, and one a tab was torn
  off into as an ordinary one.
- **A saved file is taken up at once**, settings and themes alike (`tell_of_changes`, by inotify, a folder
  not yet made included). A file that does not load leaves what is in effect, and says so in the window.
- **A key nobody knows is told of** (`Stranger`), with the line it is on, and changes nothing.
- **The panel writes one key at a time** (`Change`), keeping the comments, the order and the unknown keys of
  the file, through a file beside it that takes its place whole. A symbolic link is followed.
- **A light and a dark theme may be named together** (`Themes`), following the desktop through its settings
  portal, and programs that asked are told of the change.
- **A chord may send text of one's own** (`Sent`), which goes before any action met no better than it.
- **The chord met best wins** (`Meeting`): as written, then by its shifted sign, then by its place on a Latin
  layout, and among equals the first. What an action is bound to is put in a table as the settings are loaded
  (`Bound`), so that no key parses a chord.
- **A binding is one to four strokes** (`Strokes`), parted by `>` only where a whole stroke stands before it, so that every
  chord of one stroke means what it did. A longer one wins over a shorter that is its beginning, and one said in the file takes
  that beginning from the default chords. `Waiting` is the sequence begun: met as well as its weakest stroke, it does what a
  stroke completes, waits on where one goes on, and ends at any other key, with no timer.
- **What takes a list may be written in a line** (`Features`, `Families`), so that the panel can set it.
- **An editor is a program and its arguments**, parted at spaces and started without a shell; a path is put in whole after
  that (`Spot`). Only text by a known name (`WRITTEN`) and what begins as its
  kind does (`ONLY_LOOKED_AT`) goes to the desktop, which may go by either; of any
  other its folder is opened, since Wine and its like take what a list of dangerous ones forgets.
- **ssh is started with nothing it was not told of** (`Connection`): an address gives a user, a host and a port of plain letters,
  after a `--`, and is asked about first. A connection made again keeps the options on a list, leaves out what it carried, and
  refuses any that runs a command. Nothing is installed on a host.
- **Files go by the system's own `scp` and `sftp`** (`Transfer`, `by_sftp`), never by a client of ours, so that keys, jump hosts and passwords stay ssh's. The
  options kept are put as those two spell them (`options_of_a_transfer`), and `-s` holds `scp` to SFTP, where no shell of the
  host reads a path; what would be a pattern is escaped (`taken_as_it_is`). Nothing is sent before it was asked about, and a
  download never takes the place of a file (`free_place`).
- **A font's family is known however its words are parted**, since programs spell them differently.
- **A key of an action replaces its chords**, and a chord given to one action is taken from the defaults of
  the others, as is the first stroke of a sequence. A name that is no action's takes none.
- **The manual of the settings** is `packaging/vibeterm-config.5`, and tests hold it to name every key,
  action and the current version, and hold the chords in the manual and README examples to be free or
  their own action's.
- **Layouts** (`layouts`, a TOML file each beside the themes, folder `0700`, file `0600`) hold a tab as a saved window does, and also the command each pane
  was running. They are written only when asked for, after what they would run was shown, since any output can claim to be a command. Opening one runs them, once the
  shell has said its first prompt (`run_once_prompted`). A name can name nothing outside the folder (`fit_to_name_a_file`).
- **`[labels]` are patterns of one's own** (`Patterns`), a string or a table of `pattern` and `address`. The settings
  hold them as written; the binary compiles them as the file is loaded (`own_labels`), and one it can make nothing of is
  told of with its line and passed over, never a failure to load (`PassedOver`). An address is taken only where
  `address_to_look_up` can put words into it, as `web-search` is held to; the group of the pattern goes there, and the
  whole match is what is shown, copied and typed.
- **A host's rules** are a table each under `[hosts]`, by a name or a pattern (`rule_for`). The closest wins and leaves what it does not say to the others.
- **Saved windows** (`Record`, under `$XDG_STATE_HOME/vibeterm/`, folder `0700`, file `0600`, written
  beside and renamed whole) are kept only while `restore` under `[window]` is on, per display and
  settings file without the build. Kept: each window's size in cells and maximized or full-screen state,
  its tabs in order with any name given by hand and which is focused, each tab's splits with shares,
  focused pane and whether one fills the tab, and each pane's local folder (`Shell::folder_to_keep`). Never
  kept: what was on screen, commands, environments, program titles or ssh connections. A closed window
  stays ten seconds (`KEPT_FOR`); the last window closed leaves the record as it was, and turning the
  setting off removes the file. One process at a time reads and writes it (`record::held`), so that a launch
  after an update never opens a copy of what the older one still shows. What is written is made to fit what is read
  (`fit_for_writing`): the 32 windows changed last, 64 tabs in each. A window or tab that cannot be read is passed over alone. Only a plain launch that starts the host process reads it; `--alone`
  neither reads nor writes it.
