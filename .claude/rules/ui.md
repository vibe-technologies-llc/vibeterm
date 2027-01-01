---
paths:
  - "crates/vibeterm-ui/**"
---

# The interface

- **`vibeterm-ui` is state and layout.** It takes events and a size and gives a list of `Shape`: rectangles,
  lines of text and icons, each with a colour out of the theme. It never draws, so it is tested without a
  GPU. A `Sketch` gathers them.
- **Drawn with the cells' passes, in a font of its own** (`Fonts::interface`): Inter, else the desktop's
  sans-serif, else the terminal's. What shows a terminal, as a specimen or a theme's card, is written in the
  terminal's (`Size::is_of_the_terminal`).
- **Text is measured by what draws it.** `Measure` asks a `Ruler`, whose answer is the very `Line` the renderer
  draws, kerned and in whole pixels. A test without a font counts letters. Text drawn bold is measured bold.
- **In the same frame** as the cells. No toolkit
  (`dependencies.md`).
- **`Tabs` is never empty.** A tab opens beside the focused one and takes the focus. Closing the focused one
  focuses whichever takes its place. Closing the last says `Closed::TheLast` and changes nothing: whether
  the window goes with it is the binary's to decide. `Tabs` remembers focus order by `TabId` with no duplicates
  and drops closed or removed tabs, so `focus_the_former` steps past gone ones and does nothing when alone.
- **A tab is a `Split` of panes**, and each `Pane` is one session, known by its `PaneId` to every thread. A tab is
  named by its own name where one was given (`Rename`), else by the pane that has the keys, and told of by the one
  that needs the person most (`the_pane_that_presses_most`). One pane may fill the tab (`is_filled_by_one`) without
  the others ending. A split tab may send what is typed to every pane (`types_in_all`, decided per pane by
  `who_hears`, never while `is_filled_by_one` or across a pane that hides input on this machine (one behind ssh cannot be told), ending when one pane is left); each
  pane that hears and its tab carry `Icon::Together` and the card edge wears `Wear::together`.
- **Panes are cards on a floor** (`in_cards`), only where there are several, or one of several that fills the tab. A card is
  the terminal's own ground with round corners, and the floor (`Wear::floor`) is a shade away from it, as is the
  focused tab, which joins it. The card with the keys has its edge in the accent. A window one can see through has no
  floor of its own colour, which would be painted twice.
- **A card is named by a bar at its top** (`PaneBar`): the state, what runs and where, and buttons to fill the tab and to
  close, seen where the pointer or the keys are. It is what a pane is dragged by. The gap between two cards is pulled to
  move it, and shows a grip under the pointer.
- **A pane has a least size** (`least_pane`): its bar and a few cells. Only where there is room for two is one split
  (`has_room_beside`), and a divider stops there, pulled or moved by keys. A window that shrinks leaves the shares as
  they were set and holds only what is laid out (`laid_out_with_least`); where not all have room they share it evenly.
- **What is dragged shows where it lands** (`Landing`): beside a pane near one of its edges (`Side::nearest`), and in the
  middle nothing for a window, which is only being moved, or another pane's place for a pane. The panes make way while it
  is held, and a pane held goes to its place itself, over the others. A tab torn out passes the edge under the strip, so
  the window it leaves offers no landing until it was clear of the edges once or out of the window (`WayOut`).
- **A title is told by what runs and its folder** (`Name`): a title that is only a path says the shell and the
  path's last part, and one a program gave itself is left alone.
- **The interface wears the theme.** `Wear` works its colours out from the theme's background, foreground
  and accent, and moves each toward black or white until it can be read. So a theme of one's own needs
  nothing more to look whole, and a palette shipped is never changed for our sake.
- **`Chrome`** is the strip: the tabs and the window's buttons, at the top or the bottom (`TabsAt`). It says which `Part` is under a point. Nothing
  that opens for a while changes the size of the terminal.
- **The strip may be gone** (`TabStripShown`): with `several` there only for two tabs or more, the settings' tab counted, and in full screen with one
  tab whatever is said (`has_a_strip_for`). Without it there are no window buttons and nothing to move the window by, and the
  band where it would stand (`Layout::band`) still takes what is carried over it as a tab (`is_held_over_the_strip`). The settings opened
  over one tab show the strip and leave the terminal its size.
- **At the bottom everything of the strip is turned over**: the focused tab joins the terminal above it, and what hangs from the strip
  (`Room::hung`) hangs above it, or above the window's edge where there is none. Messages and the search stay at the top right.
- **A tab is one `State`**, worked out from its mark and its work, and its sign shows it. A title
  has its middle cut, since a path differs at its end. Every tab is as wide as any other, whatever it says, so that
  a title or a share that changes moves none of them. Together they narrow where there is no room, and the focused one always shows what closes it. A tab dragged is under the pointer (`Chrome::hold`) and the others make way.
- **The focused tab is the terminal's own ground**, joined to it in one shape (`Moving::Joined`), and the
  others are as the settings say (`TabStyle`): each on a ground of its own, or words on the strip with a line between two of
  them (`draw_what_parts`). On grounds the shape does not go from tab to tab, which would have it cross those between: it fades in where it is wanted (`MarkOfATab`), over the grounds and under the names. Between lines the ground of a tab pointed at lies over the shape, whose foot would take a bite out of it. The line is within its tab, since what moves with a tab is cut at its sides. A split tab shows its panes as a map, each in the colour of its state.
- **The `Palette` finds everything by typing**: actions with their chords, tabs, themes, which are tried on as the
  keys pass them and never by the pointer, and settings. A switch is turned there and then; any other setting opens where it is set.
  Its rows come one after another only as it opens. From then on they are one list (`Entrance::List`), scrolled by pixels with
  the choice fixed to it, and a row scrolled to is whole at once (`is_there`).
- **A `Menu` opens where the button was pressed** and holds only what can be done there: with the thing under the pointer, the
  selection, the output of the command there, the folder, the host, the panes; a tab, a pane's bar and the button for a new
  tab have their own. It never leaves the window, scrolls where it is too long, is led by the keys as well, and an item is
  taken where the button is let go of, so one press can open it and take one. What it says of a path waits for the `Seeker`, at most
  sixty milliseconds (`Awaited`). A program that asked for the mouse is told of the button instead, unless Shift is held, and
  the empty strip keeps the compositor's own menu. A selection goes to a web search only when that is chosen, and nowhere
  but into its place in the address (`address_to_look_up`).
- **A tab or a pane led to another host says so** (`Host`) on a chip in that host's colour, with the tab tinted by it. The
  colour is one of twelve (`HostColour`) by the host's name alone, the same in every window and after every start, or by the closest rule
  of the settings (`Hosts`), and made legible in every theme (`colour_of_a_host`). The name beside it does not say the host again (`Name::beside`).
- **A transfer has a tab of its own that does not take the focus** (`Transfer`). It comes forward only to have a password typed, closes by itself
  with a message once all is across, and otherwise stays with what `scp` said until Enter tries again. It is not restored with the window.
- **A host marked as production** has a red line at the top of its pane and is asked about before every paste (`is_production`). A rule that says only a
  colour never takes the mark away.
- **While the scrollback is read** (`Reading`), the command whose output is seen is on a pill at the top right that leads back to where it began, and what was written
  since is counted on its twin at the bottom, which leads to the end. The one above covers no more than it needs and goes under the search or a message in
  its corner (`in_the_corner`). Both are drawn by the render thread from the view it draws, and there is neither at the end of the scrollback.
- **Panes without the keys are dimmed** (`dim_panes`) by the ground laid over them, except those that hear what is typed. The focused pane of a window that lost the focus is not dimmed either.
- **Focus follows the pointer** (`focus_follows_mouse`, `follow_the_pointer`) only when the pointer itself moves over another pane of the shown tab, never when panes move or tabs change under a still pointer, and never while a button is held, something is dragged, an overlay, search, rename or labels are open, or a password is typed (`secret`).
- **The `Palette` is also answered from outside** (`Purpose`): the lines found in every tab, and what a layout would keep and run before it is
  saved. Then it shows what it is given and sorts nothing.
- **The scroll bar hides** (`Stirred`): it is there while the scrollback is scrolled and for a moment after, and where the pointer
  is on it. Output alone never brings it up, and it asks for one frame more, to go. `scrollbar` keeps it or leaves it out.
- **While selecting by the keyboard `/` and `?` open the search field, empty** (`MarkSearch`), looking down and up.
  Enter closes it, leaves the matches lit and takes the marker there, once they are in; Enter on nothing looks for the
  last again. `n` and `N` go on from the marker, and leaving the marking ends the search. The chord that searches is as
  it is anywhere.
- **A sequence begins wherever a chord would have done something** (`counts_here`), and not where the first stroke belongs
  to a field, to selecting by the keyboard or to the program. While it waits the corner shows the strokes struck, every key
  is the sequence's, and a press of the pointer, the focus leaving the window, a question or another tab end it
  (`stop_waiting`). Keys spent in it are not repeated into the program (`spent`). The panel shows sequences and records one stroke.
- **A bell is seen or heard** (`bell`, `Ways`): a wash of the accent over the body of each pane shown that rang, the
  compositor's sound for any pane of the window, both or neither, and a flash where the sound cannot be had. `Bells` begins
  a flash no sooner than a third of a second after the last, which panes ringing during it join, so that no flood of bells
  strobes, and asks for a sound at most every tenth of a second. A bell kept from a closed pane never flashes. The render
  thread works the wash out from the time in the frame (`wash`), thinned over a dark ground
  (`opacity_seen_as`, since the passes blend in linear light, where a little of a bright colour over black is a lot), asking for frames only while it lasts, or for the one that
  takes it away where motion is off.
- **A message is at the top right** (`Message`), under the search where that is open. Only the address of a link pointed at is at the foot, on the left.
- **A question shows what it is about** where that can be seen (`showing`), and one about something hidden begins on no
  (`unless_sure`). A low window leaves out its middle lines, never the last. What could be dressed up is told on a line of its own, uncut: the host before the user (`spelled_out`).
- **`Labels` are typed, never pressed**: no label begins another, those nearest the bottom are the shortest to reach, and any other key
  leaves. They open, copy or put at the prompt (`ByLetters`): what is typed goes the way of a paste, asked about as one
  is, and a path is quoted as a dropped file is (`typed_as`). Opening labels one's own finds only where they lead to an
  address; Ctrl and a press know nothing of them, since a finder run at each move of the pointer would match every
  pattern there. They and a `Secret` are drawn by the render thread from the lines they are on, so they stay on their text while it scrolls.
- **A password's prompt is written in the terminal's own cells**, in the place of its line and with its cursor
  (`look_at_a_prompt`), so it has the font, the size and the row of the text around it. Only the lock is drawn over them.
  It keeps the words of the program, and one that only says "password" is named by who asks. A `Secret` holds how many
  letters were typed and never which, and a program that says a star back for each is believed before that count.
- **What is asked is laid out in a `Room`**: the window, what is under the strip, and the tab a question hangs from.
- **The settings are a `Page` in place of the terminal**, with a tab like the others (`Part::SettingsTab`), always after
  the last: it narrows, scrolls and is parted as they are, and only cannot be dragged. Going to any other tab sets them aside as they are (`leave_the_settings`), and only their own end,
  Escape or their chord closes them. The sections are at the left, the open one with its groups under it, and one is shown at
  a time (`Shown`). One table (`PLACES`) says where every setting is, and a test that each is somewhere. `Changed` at the foot lists
  only what the file says otherwise, with a way to the file. What is found is headed by where it belongs, and the heading leads there. A change is seen at once and written to the settings file. There is no Apply, and each setting has a way
  back to its default. Clearing `WORD_BREAKS` writes an empty string rather than resetting it, since only white space then ends a word; its undo restores the default. Nothing can be set there that the file cannot say, and a number is held to what its type in
  `vibeterm-config` takes and no narrower. What `[send]`, `[hosts]` and `[labels]` hold is a row each (`Control::Remove`), its
  control characters written out, with a line that opens the file to add or change one.
- **A setting that does nothing yet says why** (`needs`) in place of what it is about, and can be set all the same.
- **What an option of the command line holds for a window says so there** by the same means (`held`). The panel shows what is in
  effect, that included, and `Changed` lists it; what is set there goes to the file, and the option still holds.
- **What the menu of the screen offers is chosen in the settings** (`MenuItem`), beside the menu as it would be (`Preview`). Only that menu
  is chosen: those of a tab, a pane and `+` are short and stay whole. A new item goes into `MenuItem`, or it cannot be left out.
- **Pointing changes nothing.** A theme is worn by a press or Enter, since a window that changes its colours under the
  pointer flashes. One can be copied to edit.
- **A font is seen before it is chosen.** Every family is written in itself (`Shape::Named`), and a specimen shows the one
  pointed at or stepped to, and the size, the weights and the features while they are changed (`Panel::lettered`), saying
  what is not chosen yet. The fonts read for it are let go of with the page. The families are searched in a field above them,
  which the arrows pass through on their way into the list and out of its top.
- **An open list has a field to search it and scrolls by itself** (`list.rs`): while it is open the wheel never moves the page
  behind it. It opens where there is room, and is cut to it in a low window.
- **A number is stepped by a press, runs while the button is held, and is written by pressing on it.** It is seen at once and
  said to the settings file once, when it is let go of. The number written over is selected whole, as any field's text is.
- **Every field of the interface is one `TextField`**, selected in with Shift by letter, word and to its ends, and all of it by Ctrl+A.
  Its letters are graphemes: the caret stands within none, and an edit that joins two leaves it after the whole.
  What is selected is copied, cut and pasted over by the usual keys (`edit_by_the_clipboard`), before any of them means anything else there.
- **Typing in the settings finds them** by name, by what they say and by their key in the file, and a chord
  struck finds the action it belongs to. The chords that go to a tab do that instead (`leave_the_settings_by`): the
  settings stand after the last tab, so the next one is the first, `FormerTab` returns to the focused tab, closing the tab closes them, and while they
  are set aside going round comes by them.
- **Everything is reached by the keyboard**, with the focus seen where the keys go once they lead (`is_led_by_keys`). A press
  of the pointer shows none, and the edge of the focus never glides from one setting to another.
- **All of it can be heard** (`Voice`), by a screen reader: the tabs, each terminal line by line with its caret, a message,
  and what has the keys in the settings, the palette, the search or a question, which each says of itself
  (`Aloud`). It is told what is on screen after a change (`Stage::tell_of_a_change`), at most ten times a second, and
  nothing at all while nobody listens.
- **What an input method composes is shown where the keys go** (`Sketch::composing`), in a field of the interface as in
  the terminal, and its candidates are asked for there (`Sketch::typed_at`).
- **Letters are centred by their capitals** (`Letters::top_within`), on whole pixels, in every control. A sign beside
  them has its middle where theirs is (`beside_the_letters`), or where that of the small letters is beside a name (`beside_the_name`): its side is even or odd as their height is, or it would be half a pixel off.
- **What moves says so and does not move itself** (`Moving`). The interface is drawn only when it changes; the
  `Mover`, in the render thread, puts the moving shapes where they are at each frame and says when it needs
  the next.
- **There is one motion** (`Spring`): critically damped, so nothing overshoots, and
  turned round halfway it goes on from where it is at the speed it has. What appears comes from the side
  it belongs to and fades in (`Coming`), what goes leaves the same way and sooner, drawn from the shapes it
  last had. What glides has a name (`Glider`), and a hover fades (`Sketch::glow`). A new part of the
  interface uses these and never a time of its own.
- **Panes move with all they show** (`Tiling`): a new one pushes in from its outer edge and one closed folds away there,
  one that fills the tab grows over the others, and another tab drifts in from its side.
  **Nothing blinks where a tab changes**: letters fade in only after the settings, and a new tab leaves the one before
  it on screen until its shell writes (`has_until_to_write`). A program is told its new size
  once, at the start, and never a size in between.
- **What is held is let go of by one rule** (`let_go_of_what_is_held`) when a touch is cancelled, the tab changes or the focus
  goes: a slider writes the value it shows, a tab or pane goes back, a selection stays and is copied nowhere.
- **What a hand moves is never sprung**: a tab held, a slider, a page scrolled by a touchpad (`is_held`). Nor is
  anything while the window changes its size, or its scale (`Stand`).
- **What is in motion asks for the next refresh, whatever the display's rate**; what turns without end, as a
  ring, only for its next step (`A_STEP_AROUND`).
- **Motion is short, never in the way of a key** (`latency.md`), can be turned off, and is none where the desktop
  asks for less (`IsStill`).
- **Work is shown by a ring on the tab** and in a pane's bar (`Icon::Arc`), filled as far as it is, with the share beside the name, or going round where
  no share is known. No line is drawn for it, neither under the name nor over the terminal.
- **What moves is known by its name** (`named`), which holds what kind of thing it is: a tab and a pane may have the same number.
