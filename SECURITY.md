# Security

A terminal shows bytes that may come from anyone: a file, a log, a host at the far end of `ssh`. A
flaw in how vibeterm reads them is a security bug: a crash or a hang, an allocation out of proportion
to the input, a sequence that types into the shell, reads the clipboard, or has a file read that the
person did not name.

## Reporting

Report it privately, through the repository's private reporting form (*Security*, then *Report a
vulnerability*), and not in a public issue. Say what bytes do it, what they do, and the commit you
built.

## Supported versions

vibeterm has no release yet. Fixes land on `master`, and only `master` is supported.
