# Roadmap

Open work only. An item is cut when it lands, never ticked; what it established goes into
`.claude/rules/`, and what it left over becomes an item of its own. The design behind an item is in the
rules file it names, under *Decided*.

`- [M] text`: complexity first, then what is to be built.

| Complexity | Meaning |
|---|---|
| `S` | one function or file, a test beside it |
| `M` | several modules of one crate, or a design choice inside it |
| `L` | several crates, a new subsystem or open-ended work |

The milestones are in order, and so are the items within each.

## 1. Put right

Found by reading the whole code on 2026-12-30, the worst first in each part. Done when each has a test that fails without
its mending.

What a program or a file printed can do:

- [S] **What is answered to a question about colours is only what may be typed.** OSC 21 sends a name it does not know back
  as it came (`set_or_tell_keyed`). A name is answered only where it is short and made of letters, digits, `_` and `-`;
  then every other answer that repeats what was asked is looked over for the same. Before all else here.
- [S] A picture's sides are looked at before it is decoded and widened to RGBA. A grey PNG of 20 000 by 20 000 passes the
  bound on bytes, takes 400 MB and then 1.6 GB, and only then is refused (`png`, `jpeg`, `Picture::from_rgb`).
- [M] The window thread never asks the file system where a pane is. `App::name` does at every title and OSC 7
  (`Shell::folder`: `is_dir` on a path the program chose, and a walk through `/proc`), so a mount that hangs holds up the keys.
- [M] Notifications and progress from a flood are gathered or dropped. The queues to the window and to the desktop have no
  bound, and each notification waits for its answer over D-Bus, those of other tabs behind it.
- [S] A temporary picture is deleted only by the rule of `images.md`: `may_be_deleted` judges what a link leads to and then
  removes the link, wherever it is, and a file that could not be read goes too; shared memory sent as PNG or compressed, or
  from an offset, is not looked at for what else it holds (`holds_only_a_picture`).
- [S] Children that a thread of a program started are seen (`children_of` reads those of its first thread alone), or an ssh begun
  by one is not known to lead elsewhere, and its host's files are taken for ours.

What is left behind:

- [M] A closed pane whose program is deaf to SIGHUP lets go of its thread, its pseudo-terminal and its scrollback. `Session::read`
  looks at `is_hung_up` only when there is nothing to read, so `trap '' HUP; yes` is parsed for ever at full speed, and a
  silent one is waited for in `bury` with the terminal still open.
- [S] A keyboard told not to repeat while a key is held (`RepeatInfo` with a rate of 0) forgets the key, or the window
  thread spins until it is let go of.
- [S] `WpViewporter` and `WpPresentation` are destroyed with their window, as all else is, since the connection outlives it.
- [S] What is held is let go of when a touch is cancelled, the tab changes or the focus goes: the landing stays drawn, a
  slider's value is seen and never written, and a stepper or a selection past the edge runs on.
- [S] A refused `hand_over` gives back the news it was given, or a tab dropped on a window just closing never hears that its
  program ended.
- [S] `vibeterm -e` that joined says why its window failed: `hang_up` shuts the socket before `tell_why_it_ended` writes to it.
  A launch without `-e` keeps no socket at all.
- [S] Saved windows past the bounds of `Record::check` (32 windows, 64 tabs) are written and then refused whole at the next
  start. What is written is what can be read, and one window that cannot be is passed over alone.

What programs are told and shown:

- [S] Turning off one kind of mouse reports leaves another that is on (`Modes::set`): `?1002h` and then `?1003l` ends both.
- [S] Every mouse button held is remembered and its release told. A second button takes the place of the first, whose release
  is then never sent, nor is any when the tab changes.
- [S] OSC 99 says it can tell of a notification closed (`c=1`) and never does. It is told, or not promised.
- [S] The kitty keyboard protocol asked only for events (flag 2) leaves Ctrl+A and Shift+Enter as they ever were.
- [S] A sign that grows wide by what joins it (`widen`) keeps its own colours and link, not those of the pen.
- [S] Small ones of the parser: turning wrapping on again after a full row (`?7l`, `?7h`) does not wrap the next letter;
  `CSI Z` stops at the left margin; `CSI m` keeps the protection `CSI 0 m` keeps; the keypad's application mode, answered as
  set, changes its keys.
- [S] Kitty pictures: `d=n` without a number deletes nothing, by cell nothing is deleted that is placed by placeholders, and
  one scrolled partly out of a scroll region goes on moving.
- [S] A search as plain text finds letters with their accents apart, as one by regular expression does.
- [S] bash before 5.1 with a `PROMPT_COMMAND` that ends in `;` gets no syntax error from `marks.bash`.

What is drawn:

- [M] Colours are multiplied by their alpha once and before they are blended: pictures have dark fringes, since they are made
  smaller with it apart, and glyphs of COLR fonts come from `swash` multiplied already.
- [S] In a see-through window the padding of a full-screen program is as see-through as its cells (`draw_around_the_cells`), and
  a split pane with a ground of its own by OSC 11 is not painted twice.
- [S] A frame that `MOST_TRIES` could not settle is not left on screen with letters of a page that was emptied, and a picture
  left out at `MOST_PICTURES` is drawn without waiting for the next change.
- [S] Waiting too long for an image (`TIMEOUT`, `NOT_READY`) does not build the swapchain again.
- [S] A block cursor over a placeholder draws no letter there, as the rows do not.
- [S] U+FE0E asks for a letter without colour when another font is looked for too (`Fonts::covering`).
- [S] A font that is damaged or cannot be read is passed over for the next (`monospace_in`, `covering`), and what it claims is
  bounded: the size of a cell, of a picture in it, and of a face taken out of a collection.

The interface, the settings and the desktop:

- [S] A setting chosen in the palette is shown, whatever the settings were left at. Its name is typed into the field that was
  open, or after what was sought before (`Choice::Set`).
- [S] The field that searches the fonts is reached by the keyboard, and a list keeps its place as the arrows go through it.
- [S] A pane keeps room for its bar and a cell when its divider is moved or the window shrinks. Only a new split asks
  (`has_room_beside`).
- [S] In a window of the least height an open list and a question with six lines stay within it.
- [S] Text fields go by grapheme and not by `char`, select with Shift, and copy and cut.
- [S] Small ones: Ctrl+N goes round in the palette as Down does, the card chosen begins anew when the kind of themes
  changes, and a layout cannot be named `. .`, which is saved and never seen again.
- [S] An action nobody knows under `[keys]` takes no chord from the others, and a chord written exactly wins over one met by its
  shifted sign (`ctrl+shift+=` over `ctrl+plus`).
- [S] The panel sets all that the file can (`font.size` to 144, more than 100 000 lines), and has a place for `[send]` and
  `[hosts]`. The test of `PLACES` passes over `send` only because it is empty.
- [S] A chord with Ctrl, Alt or Super never goes through compose: a dead key eats it, and one struck before Ctrl+C makes a ć.
- [S] What the compositor says of a drop's action is kept, and `finish` sent only after a copy or a move. Without one it is an
  error of the protocol, which ends every window.
- [S] A tab's drag forgets whether the one before it was wanted (`is_wanted`), and a seat that loses its pointer or its keyboard
  forgets where they were.
- [S] The socket of `joining` is trusted only in a folder that is ours and closed to others, as the copies of the scrollback
  are.

The recipes and the checks:

- [S] The Flatpak names the processor it is built for. It takes `native` from `.cargo/config.toml`, and so would run only on
  machines like the one that built it.
- [S] The DEB registers itself as `x-terminal-emulator` or does not say it provides it; the RPM asks for a monospace font and
  for cargo, where `font(:lang=en)` is met by any.
- [S] `trained.sh` works in a folder with a space in its name, and stays offline where it is told to.
- [S] The checks see what they missed: comments in `packaging/`, a crate reached under another name (`package =`), and
  actions of the workflows not pinned to a whole version, as those of the artifacts are not. `build.md` says the RPM is
  built on Debian 12; it is on Fedora.

## 2. Lived in

What only use on real desktops shows. Done when nothing here is a guess any more.

- [S] `vibeterm latency` measured again on a quiet machine: the loop that draws has changed since (faults of the GPU
  mended, saved windows, typing into several panes).
- [S] Other compositors: Mutter, Hyprland, niri, and Sway beyond its input methods. Only KWin was tried, and so were tabs
  dragged between windows, which go another way where `xdg_toplevel_drag_manager_v1` is missing.
- [S] An idle window that wakes for nothing: a thread of the D-Bus library looks around twice a second while the desktop is
  heard, seen by counting the context switches of each thread.
- [S] Input methods with IBus; Fcitx was tried in KWin with Pinyin and Anthy, in the terminal and in the palette.
- [S] Orca itself, by someone who uses it. What it is told was read back over AT-SPI by a script.
- [S] Longer harness sessions recorded, with an account: Gemini CLI, and Claude Code at work with pictures. The first
  screens of three are kept (`harnesses.md`).
- [S] Asking the harnesses that go by a terminal's name to know vibeterm's.
- [S] The menus of `vttest` not looked at yet (`terminal.md`).

## 3. Released

The recipes are in `packaging/`. The DEB, the RPM, the tarball and the Arch package of a release were each
built and installed in a container by hand; the workflows that do it have not run yet.

- [S] The `packages` and `release` workflows run once on GitHub, and what that shows put right.
- [S] ARM64 builds of the same packages. `deb/build.sh` and `tarball.sh` name no processor there yet, and so build for the
  machine they run on.
- [S] The Flatpak on Flathub. The crates are listed beside the manifest and the build was tried without a network, by hand
  in a container; `flatpak-builder` itself has not run it since, and nothing was submitted.
- [S] The Nix flake built by `packaging/trained.sh` as the other recipes are: its sandbox needs a software Vulkan driver, a
  font and the `llvm-profdata` of its compiler. And whether the Flatpak's sandbox has them, or goes on without a profile.
- [S] A screen reader tried with the Flatpak, whose permissions do not name the accessibility bus.
- [M] The first release, 0.1.0. From then on settings and theme files are migrated, never broken.

## 4. What others have

What people coming from kitty, Ghostty, WezTerm, foot or Konsole will look for and not find, the most used first.

- [L] A running vibeterm told what to do from the command line: open a tab, split, send text, go to a tab, list them.
  The socket of `joining` takes only a launch now. What a program inside the terminal may ask is to be decided first.
- [S] A bell that is seen or heard: a flash, the compositor's sound (`xdg_system_bell_v1`), or neither. Now one rung in the
  pane that has the keys does nothing at all.
- [S] What ends a word at a double click, as a setting (`BREAKS_WORDS`).
- [M] Searching while selecting by the keyboard: `/`, `?`, `n` and `N`.
- [S] Going back to the tab one came from, and another tab like this one, as actions. The second is only in a menu.
- [S] Panes changed for each other by the keyboard. `Split::swap` is there, and only a drag calls it.
- [M] A tab strip that is not there while there is one tab, where asked for, or that stands at the bottom.
- [M] Chords of several strokes, as `ctrl+a>c`.
- [M] Labels for what one's own regular expressions find, as the numbers of issues, and a way to put what was picked at the
  prompt.
- [S] Starting maximized or full screen, and one setting said on the command line for one window.
- [S] The scrollback saved to a file of one's choosing. Now the editor is given a copy that goes when it is closed.
- [S] Mouse settings: the pane under the pointer takes the keys, and the middle button does not paste.
- [S] Text that blinks (SGR 5) blinks, by the cursor's rhythm and rest. It is kept in the cells and never drawn.
- [S] The least contrast of text, bold in the bright colours, and the cursor's own colour, as settings.
- [S] XTGETTCAP answers for more of what is there, as the cursor's shape and colour, struck and slanted text, once it is
  seen which names Neovim, tmux, Helix and fish ask for.
- [S] OSC 22 as kitty has it: a stack of pointers for each screen and an answer to which shapes are known.
- [S] The colours pushed and popped (OSC 30001 and 30101, `CSI # P` and `CSI # Q`), and those of a selection set and asked.
- [M] The rest of OSC 99: icons, buttons, which are still shown, and several sent in pieces at once.
- [M] The rest of sixel: pixels that are not square, and modes 80, 1070 and 8452.
- [L] The clipboard as kitty has it (OSC 5522), for pictures and over ssh, where `wl-paste` sees the wrong machine. Reading
  asks the person first, since `terminal.md` answers no reading of it.
- [S] The caret within what an input method composes, and the text around it told.

## Later

- [L] Profiles: a shell, a font and a theme under a name.
- [L] A window that drops down from the edge of the screen by a chord.
- [M] The other axes of a variable font, as width, slant and optical size. Only the weight is set.
- [M] Kitty pictures placed relative to another, once a program met uses it.
- [L] Colours managed by the compositor, for wide-gamut displays.
- [S] A tab closed last brought back too; now the window goes with it.
- [S] The settings read to a screen reader as a whole page; now only what has the keys is.
- [M] Two fingers that pinch change the size of the text, on a touchpad (`zwp_pointer_gestures_v1`) and a touchscreen.
- [M] A font for a range of letters, as for the icons of a Nerd Font.
- [S] Settings taken in from a second file, for what differs between machines.
- [M] A picture behind the text, and a window without the focus that steps back.
- [S] What was searched for before, and typing into several tabs at once.
- [S] A tab or a pane given to another window by the keyboard.
- [L] Text of several sizes (OSC 66), once a program met uses it.
- [M] Several cursors (`CSI > ... SP q`) and dragging out of a program (OSC 72), both kitty's alone, once a program met uses them.
- [M] What runs where, as systemd tells it (OSC 3008): a container, another user, another host.
- [S] GIF and WebP by iTerm2's protocol.
- [S] The screen kept awake where asked for (`zwp_idle_inhibit_manager_v1`).
