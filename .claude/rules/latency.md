---
paths:
  - "crates/vibeterm/**"
  - "crates/vibeterm-pty/**"
  - "crates/vibeterm-vt/**"
  - "crates/vibeterm-render/**"
  - "crates/vibeterm-vk/**"
---

# Latency

The first aim of the project. Where another rule disagrees with this one, this one wins.

**The budget.** From a key arriving to its bytes written to the pseudo-terminal: the same turn of the
loop. From a program's answer arriving to the frame showing it being handed to the compositor: before
the next refresh.

**What was measured** (2026-12-29, `vibeterm latency` in KWin's virtual output at 60 Hz, a Radeon RX
7600): from a key to its presentation 1.0 ms at least, 8.9 ms in the median and 16.9 ms at most over 200
keys, so every key made the next refresh. On a real display at 144 and 180 Hz: 2.0, 6.0 and 9.1 ms.

There on 2026-12-30, from a key to the frame handed over, in the median of three runs: 0.45 ms, where it was 0.57, and as
much for the first key after a rest, where it was 1.23.

Beside others there on 2026-12-30, each with the same font, 120 by 36 cells and 10 000 lines kept, but Ghostty, which counts
bytes. A key is timed to the first frame handed over after its answer, since some draw for the key alone:

| | vibeterm | Alacritty 0.17 | Ghostty 1.4 | WezTerm | foot 1.29 | kitty 0.51 |
|---|---|---|---|---|---|---|
| from its start to the first text, ms | 17 | 68 | 168 | 62 | 18 | 114 |
| from a key to the frame handed over, ms | 0.23 | 0.29 | 0.78 | 3.49 | 0.62 | 0.31 |
| a log, MB a second | 564 | 113 | 518 | 33 | 270 | 202 |
| coloured source, MB a second | 565 | 122 | 264 | 40 | 223 | 131 |
| a harness, its live screen, MB a second | 431 | 163 | 293 | 25 | 162 | 121 |
| a harness, a session shown again, MB a second | 491 | 140 | 307 | 43 | 184 | 145 |
| many languages, MB a second | 478 | 149 | 433 | 50 | 169 | 163 |
| lines of one letter, MB a second | 556 | 137 | 61 | 26 | 94 | 19 |
| memory with the scrollback full, MB | 33 | 69 | 91 | 77 | 38 | 151 |

A pseudo-terminal alone carries some 590 MB a second, so nothing can come much faster than that.

## Threads

- *The window thread* (`App`) reads Wayland, turns keys into bytes and writes them to the pseudo-terminal
  itself. It never waits for the GPU, a font or a slow peer. `Session::write` keeps what the
  pseudo-terminal does not take yet, and the reader writes it later.
- *One reader a session* (`Shell`) reads the pseudo-terminal, parses each piece under that session's lock
  and lets go between pieces with `unlock_fair`, so a flood in one tab may not slow a key in it.
  A picture is decoded on this thread with the lock let go: `Terminal::read` pauses and hands back a
  `Job`, and only the program that sent the picture waits for it.
- *A second thread joins the reader in a flood* (`Flood`, `Rush`): after eight large pieces in a row one reads on while
  the other parses, at most half a MiB apart. What a key brings back is short, so it is parsed where it was read and
  waits for no other thread. The one that parses looks for more for a moment before it sleeps, and sleeps for good
  once the flood is over.
- *One reaper when a hung-up child lives on* (`reap::leave`), started only while one does and gone once none is left:
  waits on their pidfds with `poll` and no timer, so a closed pane keeps neither a thread nor its terminal and leaves no zombie.
- *The render thread* (`Artist`) takes the lock, copies the damaged rows into its `View`, lets go, and then
  builds and presents.
- *One seeker a window* (`Seeker`) looks at the file system for it: whether a path is there, what opens it, the hosts of ssh. A
  folder on a slow disk holds up an underline, never a key.
- *Workers for folders* (`Folders`) find each pane's local folder (`Shell::find_folder`) off the window thread and off
  `Seeker`, keeping what was found on the shell (`KnownFolder`) for names, saved windows (`Shell::folder_to_keep`) and
  `Seeker`. Repeated asks for the same pane gather into one follow-up; a pane stuck on a hanging mount keeps its own
  worker while another serves the rest. Opening a tab, split or window waits off the window thread for at most
  `FOLDER_WAIT` for a fresh answer and opens without one if it is late or already stuck, so `Session::start` is never
  handed a hanging path.
- *One more that searches every tab* (`Wide`), begun when that is first asked for, by the same pieces, which leaves what each terminal has found alone.
- *One searcher a window* (`Searcher`) looks through the scrollback for it in pieces (`Searching`), letting go of the
  terminal's lock with `unlock_fair` between them, so a long scrollback or a wrapped line never slows a key or the reader.
- *A thread for the action* (`copy_to_file`) copies the scrollback or the last command's output in pieces (`Copying`) with
  `unlock_fair` and writes a private `0600` file under `XDG_RUNTIME_DIR` outside the lock, removing it when the editor's
  pane or window ends.
- *A writer for the process* (`Recorder`) writes the saved windows (`Record`) to a private `0600` file under
  `XDG_STATE_HOME` on a thread of its own, gathered for a second after a change and at the end, so a slow disk never
  holds up a key.
- What the others tell the window thread is `News`, sent through a `Herald` into a bounded `Queue` (`Heard`), which
  wakes it without ever waiting on it: titles, bells, progress, statuses, pointer shapes, clipboard copies, prompts and hosts gather to
  the last for each pane; notices replace a waiting one with the same pane and id and drop the oldest beyond a small
  number per pane; `Ended` is never dropped, and the order of what is kept stays as it came.
- *The desktop thread* (`Desktop`, `Outbox`) speaks D-Bus for all windows on one `zbus::block_on` loop (no helper or
  second listener thread, sleeping in `epoll` with no timer), with the same per-pane bounds and round-robin
  fairness across panes: progress gathers to the last, closes go ahead of notices and mark an in-flight notice so it is
  closed as soon as its number returns, at most one notice per pane is in flight at a time, and calls time out so a
  flooding pane or a silent desktop holds up nothing and holds no unbounded memory. Before a signal is understood the
  answers that came ahead of it are taken (`let_answers_go_first`), or a press right after a notice is shown would be of
  a number not known yet. It also watches the desktop's
  accessibility status (`News::IsReadAloud`) on the same connection, so `Voice` (`accesskit_unix`) is started only once
  a screen reader is enabled; `an_idle_window_with_the_desktop_heard_wakes_for_nothing` holds that an idle window with
  the desktop heard wakes no thread repeatedly.
- **Every window is in one process** (`House`), so that a tab can go from one to another, and has its own window
  and render threads: a busy or stuck window never slows a key in another. The settings are watched and the
  desktop is heard once, for all.
- **What was closed runs on ten seconds** (`Shut`), so that it can be brought back whole. What it says meanwhile is
  kept and heard then.
- **A session outlives its window.** `Shell::move_together` changes who hears of a tab's sessions while nothing can be said, and what
  the old window had not read yet goes along, in order. Each `View` has a number of its own, so the first
  look of another window copies everything and no damage is lost between two.
- **A launch joins the process already running** (`joining`), of the same build, display and settings, through a
  socket in the runtime folder, handing over its folder, its environment, its window options and what to run. Without an answer
  in two seconds it runs by itself, as it does with `--alone`. With `-e` it waits for its program, says where it was
  launched why that could not be started (`tell_why_it_ended`), and one
  that found no process to join takes in no others. The socket is used only in a folder that is ours and closed to others
  (`open_closed_dir`), and only with a peer of the same user; else each runs by itself.
- **A running vibeterm is told what to do over the same socket** (`telling`, `ToldOrder`): `list`, `open-tab`, `split`,
  `focus` and `send`. Every message on the socket carries a magic and `PROTOCOL_VERSION` header with a bounded length
  (`MOST_CONTROL_BYTES`), concurrent peers are capped (`MOST_PEERS`), reads and writes time out (`LONGEST_ANSWER`),
  and work for a window is sent through `News::Told` with a one-shot `Reply` so no peer ever holds up a window thread.
  An older or newer build that answers with another version or an unframed reply is met with a clear error.
- **Programs inside a pane are refused by default** (`origin_of_peer`), unless `obeys_programs_inside` is set; plain
  launches remain allowed. Because `unsafe` is forbidden outside `vibeterm-vk` and `rustix` exposes no safe
  SO_PEERPIDFD wrapper, the peer is identified by `socket_peercred` and pinned at once with `pidfd_open` and an open
  `/proc/<pid>` directory descriptor while verifying the socket has not hung up and the process has not exited, guarding
  against pid reuse. A peer that descends from any pane's child (`PaneOrigin`), shares a pane's session or controlling
  terminal, holds an open descriptor to a pane's pseudo-terminal, carries the marker every pane is started with (`INSIDE`) in its
  environment, whichever vibeterm started it, or whose origin cannot be determined is refused before any window is queried (so `list` reveals no titles
  or folders to it). What this guard does not cover: a hostile program of the same user can escape its descent by
  combining `setsid`, double-forking, closing terminal descriptors and scrubbing its environment, or by asking an
  external daemon such as `systemd-run`, D-Bus or a multiplexer started outside vibeterm (for example `tmux` attached
  from a pane) to run the command; this is a guard and no sandbox.

## How a window comes up

What a first frame needs is begun at once and side by side. `Making` loads the driver, and once the window is there
goes on to the device and the pipeline (`Primed`), while the fonts are found, the window is laid out and the shell is
started. Loading the driver is more than half of what is left, and nothing here can shorten it.

- **No thread is started while the driver loads.** Starting one takes a lock the C library holds for as long, so the
  threads a window needs are gathered before it (`crew`), and wait for their work.
- **The keymap and the compose file are read on a thread of their own** (`Keys`), and only a key, or a modifier held
  down, waits for them.
- **What the font files say is remembered** (`Remembered`) in the cache folder by folder. A folder whose time has not
  changed is taken as it was, its files unseen, as fontconfig does; in one that has, only a file that is new or
  changed is read.
- **Only the plain face is read at first**, and a bold or a slanted one when a letter first needs it, which takes a
  millisecond once and saves some 3 MB for each that is never used. Of a collection only the face that is wanted is read
  (`face_out_of_a_collection`): Inter's holds 36 in 12 MB. What each font covers is read once the first frame
  has been seen (`learn_the_fonts`), or when a letter needs it sooner.

## When a frame is drawn

`Stage` is what is to be seen next, and says when the render thread's turn is.

- **Only when something changed**: damage, the cursor, a selection, the interface. An idle terminal draws
  nothing and wakes for nothing. A blinking cursor rests, shown, ten seconds after the last key.
- **Once a refresh** by the compositor's frame callback, which a hidden window never gets.
- **At once after a key**: `Stage::struck` owes the next change a frame that waits for no callback. So does
  a change of size. It is called before the key's bytes are written, since an answer may be there before the writer is back.
- **The first key after a rest spends no frame on the cursor.** A cursor that was hidden by its blinking is shown with the
  answer, and by itself only where none came within `AN_ANSWER_COMES_WITHIN`. Drawn at once, it was in the answer's way.
- **A key rouses the device** (`Painter::rouse`): a submission of nothing, made while the program still thinks. The bus and
  the GPU sleep between keys, and the first write to its memory waits some 0.25 ms for them. Quads kept in the host's
  memory only move that wait to where the GPU reads them.
- **The last frame is waited for before the terminal is looked at**, so what comes meanwhile is in the frame.
- **A pane beside never slows the one that has the keys.** What it says waits for the refresh and never spends the
  frame a key is owed (`has_changed_beside`), and an update it is in the middle of is passed over, not waited for.
- **Motion comes after keys.** What glides in the interface (`Mover`), a gliding scroll, a cursor on its way
  and the ring that goes round ask for the next frame only while they move, and only by the callback.
  `takes_its_turn` never spends on them the frame a key is owed. A frame of motion already handed over can
  still cost a key one refresh, so a cursor that moves by a letter or two moves at once (`CursorGlide`), and
  only a jump glides. It never glides in a pane that is itself on its way. After a clear or a new line the cursor stays
  where it was seen until the prompt is there (`wait_for_a_prompt`), and then goes straight to its place; the letters wait for nothing.
- **A cursor that only follows what is written never glides** (`follow_what_is_written`): in a program that takes whole lines, and in one
  on another host with no key struck of late. A line written again and again, as cargo's progress, has the cursor at its end for a moment
  between two writes, so a new column counts once the cursor rests there for 40 ms or was away for 100 ms, and the first column at once.
- **A synchronized update (mode 2026) is never seen half done.** `Shell::look` waits for its end, at most
  150 ms from its start. `Terminal::read` pauses at the end of one so that a program sending them back to
  back cannot keep every frame from being taken.

**How it is presented.** Mailbox where offered, so handing over a frame never blocks and the newest one
is shown; else FIFO. One frame is in flight either way.

**Memory.** A frame allocates next to nothing once warm. Buffers are sized to the grid and kept. A window takes some 17 MB
of our own; as much again is the driver's files, which other programs share. A font is read whole, so the first Chinese
letter shown costs its font's 16 MB.

## Measuring

- Only a frame drawn after the answer arrived is timed (`is_an_answer`), or a leftover frame of motion would pass
  for it.
- `vibeterm latency`, a hidden command: a window that types into `cat` and times each key to the frame handed over
  and to the presentation the compositor reports, for keys in a row and for keys after a rest (`A_REST`). A change to the
  path of a key says what it did to them. The first of the two is ours alone and hardly differs between runs.
  KWin settles into one of two rhythms a run, with a median of 9 or 12 ms at 60 Hz, so two builds are told apart by their presentation only in
  several runs of each, side by side.
- `cargo bench -p vibeterm-vt`: the parser and the screen over a recorded session, source code and
  coloured text, in bytes a second, or over the files it is given.
- `cargo bench -p vibeterm-vt --bench keeping`: what is done with a full scrollback, as a change of width and a search.
- `cargo bench -p vibeterm-vt --bench picturing`: a picture from the bytes a program sends to its pixels.
- `cargo bench -p vibeterm-render`: what a frame costs the processor, off screen, from the look at the terminal to the
  frame handed to the driver. `VIBETERM_GPU` names another device.
