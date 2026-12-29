---
paths:
  - "crates/vibeterm-config/**"
  - "crates/vibeterm-theme/**"
  - "crates/vibeterm/**"
---

# Settings and themes

## Built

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

## Decided

- **A saved file is taken up at once**, settings and themes alike. A file that does not load leaves what is
  in effect, and says so in the window.
- **A key nobody knows is told of**, with the line it is on, and changes nothing.
- **A light and a dark theme may be named together**, following the desktop.
