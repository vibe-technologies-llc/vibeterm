---
paths:
  - "crates/vibeterm-vt/**"
  - "crates/vibeterm-pty/**"
---

# The terminal

## The child

- **`Session` is a child on a pseudo-terminal.** Its size is told before the child starts, in cells and
  pixels, so a program that asks at once is answered right. It ends when its child does, though something
  else still holds the terminal. Once hung up, `Session::read` stops at once, and a child that lives on
  is left to one shared reaper (`reap::leave`) that waits on its pidfd until it ends, so the pseudo-terminal
  and the pane can be dropped without leaving a thread or a zombie behind.
- **A child is told `TERM=xterm-256color`, `COLORTERM=truecolor` and its `TERM_PROGRAM`**, and inherits
  the rest but the activation token. That `TERM` has an entry on every host one can `ssh` to; what vibeterm
  does beyond it is found by asking the terminal. An entry of our own was weighed and passed over: it
  would be missing on every other host.
- **`TERM_FEATURES` says what vibeterm can do** in the letters of iTerm2's feature reporting, and names only what it does. cargo shows its
  progress (OSC 9;4) to who says `P` there, or is one of the few it knows by name.
- **A child ignores no signal because vibeterm was started ignoring it.** A script starts what it puts in
  the background deaf to SIGINT, and that is inherited through `exec`. A handler is not, so
  `give_none_ignored` puts one over each ignored signal.

- **Who is in front is asked of the kernel** (`InFront`), never of the title or the output: the group that has the terminal
  and every thread's children, by `/proc`. A name can be taken by anyone, so a password's prompt is believed only of a process whose
  effective user is root (`who_may_ask_for_a_password`), with echo off and signals on. The owner of its folder in `/proc` proves
  nothing, since a process that forbids being dumped is shown as root's.
- **Ctrl with Backspace or Delete deletes a word, of a path one piece** (`deletes_a_word_by`), since fish takes the whole
  path and bash a letter for them. The bash and zsh we set up know keys of their own for it; any other shell is sent what
  Alt does. A program that fills the screen or asks for keys by their names is sent the keys, as is one that asks for a password.
- **A program that leads elsewhere** (`leads_elsewhere`: ssh, a container) names no file of this machine: its paths are not
  offered, a picture it names by a file is refused, neither read nor deleted, and the folder it tells of is not gone to. It is
  followed through what starts another terminal, as sudo does, and holds for half a minute after it is gone, since what it wrote
  may be read later. Inside a local multiplexer it cannot be told. In a Flatpak nothing can
  (`may_lead_elsewhere`), so there no path is offered and no picture is taken by a file's name.

- **Where a pane is led is read from what leads there** (`led_by`, `host_in`): the arguments of ssh, sftp, mosh, a container's `exec` and
  their like, and only of a process that reads the terminal, so that `git` going over ssh colours nothing. It is found by the
  reader when who is in front changes, and told to the window (`IsOn`) only when the host is another. In a Flatpak only a connection made by
  vibeterm itself is known.

## The parser and the screen

- **The parser is ours**: the state machine of DEC's VT500, as Paul Williams drew it, with OSC, DCS and
  APC strings handed over whole. It takes any split of its input alike, holds no more than a set length
  of any string, and has a fast path for runs of plain text and for control sequences that come whole.
- **A `Cell` is 16 bytes** and holds one `char`. What joins it, its link and the colour of its underline are
  in `More`, a side table of the row, which `has_more` says to look in.
- **A `Colour` stays as the program said it** (`Default`, `Indexed`, `Direct`) and is resolved while drawing,
  so a change of theme recolours what is already on screen. What a program set by OSC 4, 10 to 12, 17, 19 or 21 lies
  over the theme and outlives a change of it. The colour stack (`CSI # P`, `CSI # Q`, `CSI # R`, OSC 30001 and 30101)
  keeps what the program said (`Said`), never resolved colours, so a theme changed meanwhile still shows through; a
  selection takes each pane's own selection colours (`Colours`) when said.
- **Pointer shapes (`NamedPointer`) sit in `vibeterm-core`**, so `vibeterm-vt` and `vibeterm-wayland` share one list of
  known shapes. A plain `OSC 22 ; default` gives the pointer back, as programs mean by it, and `=default` is the arrow. OSC 22 keeps a bounded stack per screen, switching screens updates the pointer to that screen's, and a
  reset clears both.
- **XTGETTCAP (`tell_capabilities`, `CAPABILITIES`)** answers only what vibeterm truly implements. Checked on 2026-12-31
  against sources and installed binaries: Neovim queries `Tc`, `RGB`, `setrgbf` and `setrgbb` (in `defaults.lua`); fish
  4.9.3 queries `indn` and `query-os-name`; tmux 3.8 does not query XTGETTCAP of the outer terminal (it uses DA,
  XTVERSION, DECRQM, OSC 10/11/7501 and `terminfo`, and exposes its own capability table for inner programs); Helix and
  Claude Code 2.1.358 do not query XTGETTCAP.
- **A row knows how far it was written, and whether all of it is plain** (`has_styles`, `has_other_letters`), so
  clearing, copying and packing touch no more than that. Whatever changes a cell goes through the methods of `Row`,
  which keep it so; the cells themselves are given out only to be read. A `Grid` scrolls by the order of its rows
  and moves none.
- **Width is counted by grapheme cluster** where a program asks for it (mode 2027), else by character.
- **Scrollback is rows packed** as they leave the screen, bounded by the lines kept: their letters as UTF-8 and their
  styles in stretches, one after the other in pages (`Page`) used again once their rows are dropped, so a line costs
  no allocation. What few rows have, links, joined letters and marks, is kept beside (`Beside`). `Packed` is a look
  at one. The alternate screen has none. A new width wraps lines again, and a `Mark` carries the cursor and the
  pictures to where their text went; a new height only moves rows between the history and the screen (`moved_up_or_down`). `Copying` reads it or the last command's output in bounded pieces, joining
  wrapped rows and cutting trailing blanks. It and `Searching` read a plain line of the history where it
  is kept (`line_as_kept`) and unpack only the others, into one row used over.
- **What a cell wears is one word** (`Style`: two colours and the attributes in 64 bits), in the pen, the cells and the
  history alike, so it is set, compared and kept in one go. **On the parser's path a value is read as wide as it was
  written**: numbers written narrow and read wide wait for the store to land, which cost a third of a coloured line and is
  why `Parameters` keeps whole `u32`s. `Letters` is never cleared between lines, only written over.
- **Lines that would scroll by unseen are never written to the grid** (`Terminal::skim`): where whole lines follow one
  another at the bottom margin, all but about the last screenful are packed at once (`Gathered`) and go to the history, or
  nowhere where none is kept; the parser then writes the rest as ever. It reads letters of any script that join nothing,
  colours, tabs, moves to the right and an erased end of line, wraps what is long, and stops at anything else. A look that
  came to nothing is followed by a longer and longer rest (`skimmed_in_vain`). What is left is the same as byte by byte, which
  a test holds for random lines, modes and margins; whatever is added there is added to that test.
- **A shell that marks its prompts (OSC 133)** leaves `Marks` on the rows, with the code and the time of a
  command that ended, which go with them into the scrollback and over a resize. By them one goes from prompt
  to prompt, takes a command's output, of the last or of the one a line belongs to (`output_at`), sees beside a prompt how its command went, and is told when a long one
  ends. The text of a command is kept whole (`Commands`, the last thousand) only where the shell said it by `cmdline_url`: kitty's `cmdline` is quoted for a
  shell and is only shown. Running one again puts it at the prompt as a paste is, so it is asked about as one is and Enter stays the person's. A new prompt also ends the progress and the work of a program that died without saying so.
- **bash and zsh are taught to mark theirs** (`crates/vibeterm-pty/shells`) by how they are started: their own start-up
  files are read as ever and none is changed. fish does it by itself. `shell-marks` turns it off.
- **Where the view stands is a line and a part of one.** `Glide` eases it toward where a scroll went, by the time
  it is told, and `scroll_finely` moves it by a finger's width. What is typed goes to the end at once
  (`show_the_end`), and output never glides.
- **A flick goes on after the fingers lift** (`Coast`): where it ends is known at once and what is left to go is worked out
  from the time of each frame, so it needs no timer. A press, a key or another scroll halts it where it is.
- **A line has a number that never changes** while it is kept, so a selection, a match or a picture holds
  its place while more is written.
- **Search (`Searching`, `SearchOptions`)** runs in pieces with switches for case, whole words and regular
  expressions. A regular expression runs on one joined line at a time and cuts a wrapped line after 64 Ki cells;
  plain text has no such cut. A pattern can take seconds on one line, so lines are gathered under the terminal's lock and
  matched outside it (`match_lines`). An invalid or oversized pattern clears matches without raising an error.
- **What is never answered**, since the answer is typed into the shell: the window's title, the clipboard
  (OSC 52 writes, and reading is passed over), and the checksum of a rectangle, which reads the screen.
  What was asked is said back only where it is a short, plain name (`can_be_said_back`): an Enter in it would run a command.
- **A paste is stripped of control characters**, the end of a bracketed paste above all. `Pasting` says before that whether
  it would run at once or hides something, and the window asks.
- **What is on screen is found by one finder** (`everything_found`, `paths_at`): addresses, paths with their line, commits.
  It gives every reading of a path, likeliest first, and never looks at a file; whoever asked does. It
  looks no further than a few rows beside the screen, so nothing printed makes it slow.
- **One's own patterns** (`OwnPatterns`, at most `MOST_OWN_PATTERNS`) are matched on the same joined lines, copied out
  under the terminal's lock (`lines_seen`) and matched outside it, with the limits of a searched pattern. A pattern that
  matches the empty string is refused and an empty match passed over. `put_among` takes a built-in find out where one's
  own overlaps it; of two of one's own the one that begins first, then the longer, then by name.
- **A `Marker` selects by the keyboard**, a cursor that goes over the scrollback and is drawn in place of the program's.
  It keeps what is `Sought` for as long as it lasts, and goes to the nearest match strictly past it either way, round the
  ends, never to one the scrollback has dropped (`go_to_a_match`). While it is what seeks, matches that come in leave the
  view where it is, and the current one is the one under it (`seek_from_the_marker`).
- **A click at a prompt is a `Reach`**: a shell that says `click_events=1` is told of it, as fish is, and any other is sent
  arrow keys, inside the wrapped line alone and never into what it only suggests.
- **Everything a program sends is bounded**: string lengths, parameters, titles, links, pictures.

## Tests

- `random.rs` writes mutated sequences and pieces of a recorded session at a terminal that is resized,
  scrolled, searched and selected in. `VIBETERM_RANDOM_SECONDS` runs it for longer.
- `recorded.rs` replays each session in `tests/recorded`, in pieces of several sizes, and compares the
  screen with the one kept beside it.

**`esctest`** (ThomasDickey/esctest2, 2026-12-29, as `xterm`, VT level 4, DEC's margins): 406 pass and 190
fail. It reads the screen by the checksum above, so a driver of its own answered that for the run. What
fails, and why it stays:

| Tests | Why |
|---|---|
| rectangles: DECCARA, DECCRA, DECERA, DECFRA, DECRARA, DECSERA | VT420 commands; we say VT220, and no program met uses them |
| colours as CIE, TekHVC and RGBi, special colours (OSC 5) | nothing met uses them |
| window commands: move, iconify, maximize, a size | a program does not manage the person's window |
| titles read back, title modes | never answered |
| DECCOLM, DECSCL, the levels in DA | no 132-column switch and no older terminals played |
| ISO protection (SPA, EPA) | DEC's protection is kept, the other is not met |
| SGR read back | asked by a sequence of xterm's own |

**`vttest`** 2.7 (2026-12-29), its menus 1, 2, 3 and 8 looked at screen by screen: all as they should be but those
for 132 columns, which stay 80 wide. It showed that an inverse cell went unseen on an inverse screen.
Its menus 4 to 7 and 9 to 11 were not looked at.
