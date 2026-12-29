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

Beside Alacritty 0.17 and Ghostty 1.4 there, each with the same font, 120 by 36 cells and 10 000 lines kept:

| | vibeterm | Alacritty | Ghostty |
|---|---|---|---|
| from its start to the shell running | 9 ms | 56 ms | 170 ms |
| from its start to the first frame | 19 ms | 69 ms | 143 ms |
| from a key to the frame handed over | 0.2 ms | 0.3 ms | 18 ms |
| a log, MB a second | 564 | 125 | 539 |
| coloured source, MB a second | 300 | 126 | 264 |
| a harness, MB a second | 397 | 165 | 310 |
| many languages, MB a second | 428 | 151 | 401 |
| every letter of Unicode, MB a second | 542 | 129 | 527 |
| lines of one letter, MB a second | 539 | 139 | 62 |
| memory with the scrollback full | 49 MB | 70 MB | 111 MB |

A pseudo-terminal alone carries some 590 MB a second, so plain text cannot come much faster.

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
- *The render thread* (`Artist`) takes the lock, copies the damaged rows into its `View`, lets go, and then
  builds and presents.
- *One seeker a window* (`Seeker`) looks at the file system for it: whether a path is there, what opens it, the hosts of ssh. A
  folder on a slow disk holds up an underline, never a key.
- *One searcher a window* (`Searcher`) looks through the scrollback for it in pieces (`Searching`), letting go of the
  terminal's lock with `unlock_fair` between them, so a long scrollback or a wrapped line never slows a key or the reader.
- *A thread for the action* (`copy_to_file`) copies the scrollback or the last command's output in pieces (`Copying`) with
  `unlock_fair` and writes a private `0600` file under `XDG_RUNTIME_DIR` outside the lock, removing it when the editor's
  pane or window ends.
- *A writer for the process* (`Recorder`) writes the saved windows (`Record`) to a private `0600` file under
  `XDG_STATE_HOME` on a thread of its own, gathered for a second after a change and at the end, so a slow disk never
  holds up a key.
- What the others tell the window thread is `News`, sent through a `Herald`, which wakes it.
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
  that found no process to join takes in no others.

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
  millisecond once and saves some 3 MB for each that is never used. What each font covers is read once the first frame
  has been seen (`learn_the_fonts`), or when a letter needs it sooner.

## When a frame is drawn

`Stage` is what is to be seen next, and says when the render thread's turn is.

- **Only when something changed**: damage, the cursor, a selection, the interface. An idle terminal draws
  nothing and wakes for nothing. A blinking cursor rests, shown, ten seconds after the last key.
- **Once a refresh** by the compositor's frame callback, which a hidden window never gets.
- **At once after a key**: `Stage::struck` owes the next change a frame that waits for no callback. So does
  a change of size.
- **A pane beside never slows the one that has the keys.** What it says waits for the refresh and never spends the
  frame a key is owed (`has_changed_beside`), and an update it is in the middle of is passed over, not waited for.
- **Motion comes after keys.** What glides in the interface (`Mover`), a gliding scroll, a cursor on its way
  and the sweeping progress bar ask for the next frame only while they move, and only by the callback.
  `takes_its_turn` never spends on them the frame a key is owed. A frame of motion already handed over can
  still cost a key one refresh, so a cursor that moves by a letter or two moves at once (`CursorGlide`), and
  only a jump glides. It never glides in a pane that is itself on its way. After a clear or a new line the cursor stays
  where it was seen until the prompt is there (`wait_for_a_prompt`), and then goes straight to its place; the letters wait for nothing.
- **A synchronized update (mode 2026) is never seen half done.** `Shell::look` waits for its end, at most
  150 ms from its start. `Terminal::read` pauses at the end of one so that a program sending them back to
  back cannot keep every frame from being taken.

**How it is presented.** Mailbox where offered, so handing over a frame never blocks and the newest one
is shown; else FIFO. One frame is in flight either way.

**Memory.** A frame allocates next to nothing once warm. Buffers are sized to the grid and kept. Three panes take some
32 MB of our own; as much again is the driver's files, which other programs share.

## Measuring

- Only a frame drawn after the answer arrived is timed (`is_an_answer`), or a leftover frame of motion would pass
  for it.
- `vibeterm latency`, a hidden command: a window that types into `cat` and times each key to the
  presentation the compositor reports. A change to the path of a key says what it did to them.
- `cargo bench -p vibeterm-vt`: the parser and the screen over a recorded session, source code and
  coloured text, in bytes a second, or over the files it is given.
