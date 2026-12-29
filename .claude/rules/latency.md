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
keys, so every key made the next refresh. A first frame is drawn some 50 ms after the compositor is
reached. `cat` of 60 MB of text took 0.45 s.

## Threads

- *The window thread* (`App`) reads Wayland, turns keys into bytes and writes them to the pseudo-terminal
  itself. It never waits for the GPU, a font or a slow peer. `Session::write` keeps what the
  pseudo-terminal does not take yet, and the reader writes it later.
- *One reader a session* (`Shell`) reads the pseudo-terminal, parses each piece under that session's lock
  and lets go between pieces with `unlock_fair`, so a flood in one tab may not slow a key in it.
  A picture is decoded on this thread with the lock let go: `Terminal::read` pauses and hands back a
  `Job`, and only the program that sent the picture waits for it.
- *The render thread* (`Artist`) takes the lock, copies the damaged rows into its `View`, lets go, and then
  builds and presents.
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
  socket in the runtime folder, handing over its folder, its environment and what to run. Without an answer
  in two seconds it runs by itself, as it does with `--alone`. With `-e` it waits for its program, and one
  that found no process to join takes in no others.

## How a window comes up

What a first frame needs is begun at once and side by side: the Vulkan instance (`instance_in_the_making`), the
fonts and the connection to the compositor.

- **What the font files say is remembered** (`Remembered`) in the cache folder, each by its size and its time, so
  only a file that is new or changed is read. Without the cache every file is read, which on a machine with 2900
  faces was more than half of the wait.
- **Only the plain face is read at first**; the others and what each font covers are read once the first frame has
  been seen (`learn_the_fonts`), or when a letter needs them sooner.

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
  only a jump glides.
- **A synchronized update (mode 2026) is never seen half done.** `Shell::look` waits for its end, at most
  150 ms from its start. `Terminal::read` pauses at the end of one so that a program sending them back to
  back cannot keep every frame from being taken.

**How it is presented.** Mailbox where offered, so handing over a frame never blocks and the newest one
is shown; else FIFO. One frame is in flight either way.

**Memory.** A frame allocates next to nothing once warm. Buffers are sized to the grid and kept.

## Measuring

- Only a frame drawn after the answer arrived is timed (`is_an_answer`), or a leftover frame of motion would pass
  for it.
- `vibeterm latency`, a hidden command: a window that types into `cat` and times each key to the
  presentation the compositor reports. A change to the path of a key says what it did to them.
- `cargo bench -p vibeterm-vt`: the parser and the screen over a recorded session, source code and
  coloured text, in bytes a second.
