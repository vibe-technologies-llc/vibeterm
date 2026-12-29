# Error handling

Per crate: one `thiserror` enum `Error` and `pub type Result<T>`. A variant names one failure and
carries the typed values that describe it.

- **No stringly descriptions**: no `String`, `Box<dyn Error>`, `anyhow` or `eyre` as an
  *explanation*, in a library or the binary. A string appears only to *identify* what was typed or
  named (`FamilyMissing { family }`, a `PathBuf`).
- **A foreign error is kept, not flattened**, as a field named `source` beside what was being done:
  `Read { path, source }`. Where one foreign type serves many calls, an enum of the operations goes
  with it, as `Op` does for Vulkan.
- **`transparent` only where the layer adds no context**; `#[from]` only where the lower error has
  every field the upper would add.
- **A variant lands with the code that raises it**, and one nothing constructs is removed.
- **`size_of::<Error>() <= 128`**: `result_large_err` is denied workspace-wide and every crate with an
  `Error` has the test `error_stays_small_enough_for_result_large_err`. A large foreign error is boxed
  by its name, as `Box<toml::de::Error>`.
- **A binary prints the error and then each cause below it.**
- **A finding is not a failure.** What is wrong with one of many is data handed back beside the rest:
  `Catalog` keeps the themes it refused and goes on, and the checks of `xtask` return every `Fault`.
- **Bytes from a program are never an error.** A sequence the terminal does not know is passed over.
  Nothing a child writes ends a session, let alone the window.
