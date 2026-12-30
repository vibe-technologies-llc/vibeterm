use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use toml::Value;

use crate::{Error, Result, source};

pub const SOURCES_FILE: &str = "packaging/flatpak/cargo-sources.json";

const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";
const CARGO_CONFIG: &str = "[source.vendored-sources]\ndirectory = \"cargo/vendor\"\n\n[source.crates-io]\nreplace-with = \"vendored-sources\"\n";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Crate {
    pub name: String,
    pub version: String,
    pub checksum: String,
}

pub fn crates_in(lock: &str, path: &Path) -> Result<Vec<Crate>> {
    let table: toml::Table = toml::from_str(lock).map_err(|source| Error::LockFile {
        path: path.to_path_buf(),
        source: Box::new(source),
    })?;

    let packages = match table.get("package") {
        Some(Value::Array(items)) => items,
        Some(_) => return Err(Error::MalformedLockEntry { field: "package" }),
        None => return Ok(Vec::new()),
    };

    let mut found = Vec::new();

    for entry in packages {
        let Some(package) = entry.as_table() else {
            return Err(Error::MalformedLockEntry { field: "package" });
        };

        let Some(source_value) = package.get("source") else {
            continue;
        };

        let name = string_field(package, "name")?;
        let version = string_field(package, "version")?;
        let Some(origin) = source_value.as_str() else {
            return Err(Error::MalformedLockEntry { field: "source" });
        };

        if origin != CRATES_IO {
            return Err(Error::UnsupportedCrateSource {
                name: name.to_owned(),
                origin: origin.to_owned(),
            });
        }

        let checksum = match package.get("checksum") {
            Some(Value::String(hash)) => hash.to_owned(),
            Some(_) => return Err(Error::MalformedLockEntry { field: "checksum" }),

            None => {
                return Err(Error::MissingChecksum {
                    name: name.to_owned(),
                    version: version.to_owned(),
                });
            }
        };

        found.push(Crate {
            name: name.to_owned(),
            version: version.to_owned(),
            checksum,
        });
    }

    found.sort();
    Ok(found)
}

pub fn sources_json(lock: &str, path: &Path) -> Result<String> {
    let crates = crates_in(lock, path)?;
    let mut out = String::from("[\n");

    for item in &crates {
        let dest = format!("cargo/vendor/{}-{}", item.name, item.version);
        let url = format!(
            "https://static.crates.io/crates/{}/{}-{}.crate",
            item.name, item.name, item.version
        );
        let checksum_file = format!(
            "{{\"package\": \"{}\", \"files\": {{}}}}",
            escaped(&item.checksum)
        );

        let _ = writeln!(out, "  {{");
        let _ = writeln!(out, "    \"type\": \"archive\",");
        let _ = writeln!(out, "    \"archive-type\": \"tar-gzip\",");
        let _ = writeln!(out, "    \"url\": \"{}\",", escaped(&url));
        let _ = writeln!(out, "    \"sha256\": \"{}\",", escaped(&item.checksum));
        let _ = writeln!(out, "    \"dest\": \"{}\"", escaped(&dest));
        let _ = writeln!(out, "  }},");

        let _ = writeln!(out, "  {{");
        let _ = writeln!(out, "    \"type\": \"inline\",");
        let _ = writeln!(out, "    \"contents\": \"{}\",", escaped(&checksum_file));
        let _ = writeln!(out, "    \"dest\": \"{}\",", escaped(&dest));
        let _ = writeln!(out, "    \"dest-filename\": \".cargo-checksum.json\"");
        let _ = writeln!(out, "  }},");
    }

    let _ = writeln!(out, "  {{");
    let _ = writeln!(out, "    \"type\": \"inline\",");
    let _ = writeln!(out, "    \"contents\": \"{}\",", escaped(CARGO_CONFIG));
    let _ = writeln!(out, "    \"dest\": \"cargo\",");
    let _ = writeln!(out, "    \"dest-filename\": \"config.toml\"");
    let _ = writeln!(out, "  }}");

    out.push_str("]\n");

    Ok(out)
}

pub fn write_sources(root: &Path) -> Result<PathBuf> {
    let lock_path = root.join("Cargo.lock");
    let lock = source::read(&lock_path)?;

    let rendered = sources_json(&lock, &lock_path)?;
    let out_path = root.join(SOURCES_FILE);

    fs::write(&out_path, rendered).map_err(|source| Error::Write {
        path: out_path.clone(),
        source,
    })?;

    Ok(out_path)
}

fn string_field<'a>(package: &'a toml::Table, field: &'static str) -> Result<&'a str> {
    package
        .get(field)
        .and_then(Value::as_str)
        .ok_or(Error::MalformedLockEntry { field })
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());

    for letter in text.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(letter),
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Crate, crates_in, sources_json};
    use crate::Error;

    const SAMPLE_LOCK: &str = "\
version = 4

[[package]]
name = \"vibeterm\"
version = \"0.1.0\"

[[package]]
name = \"zeta\"
version = \"1.2.3\"
source = \"registry+https://github.com/rust-lang/crates.io-index\"
checksum = \"aaaa\"

[[package]]
name = \"alpha\"
version = \"0.4.0\"
source = \"registry+https://github.com/rust-lang/crates.io-index\"
checksum = \"bbbb\"
";

    #[test]
    fn workspace_crates_are_omitted_and_registry_crates_are_sorted() {
        let crates = crates_in(SAMPLE_LOCK, Path::new("Cargo.lock")).unwrap();

        assert_eq!(
            crates,
            [
                Crate {
                    name: "alpha".to_owned(),
                    version: "0.4.0".to_owned(),
                    checksum: "bbbb".to_owned(),
                },
                Crate {
                    name: "zeta".to_owned(),
                    version: "1.2.3".to_owned(),
                    checksum: "aaaa".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn a_lock_with_one_more_crate_produces_a_different_flatpak_list() {
        let extended = format!(
            "{SAMPLE_LOCK}\n[[package]]\nname = \"extra\"\nversion = \"0.1.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"cccc\"\n"
        );

        let base = sources_json(SAMPLE_LOCK, Path::new("Cargo.lock")).unwrap();
        let with_extra = sources_json(&extended, Path::new("Cargo.lock")).unwrap();

        assert_ne!(base, with_extra);
        assert!(with_extra.contains("https://static.crates.io/crates/extra/extra-0.1.0.crate"));
        assert!(with_extra.contains("\"dest-filename\": \"config.toml\""));
    }

    #[test]
    fn a_non_crates_io_source_is_refused() {
        let lock = "\
[[package]]
name = \"custom\"
version = \"0.1.0\"
source = \"git+https://example.org/custom.git#abc\"
";

        let error = crates_in(lock, Path::new("Cargo.lock")).unwrap_err();

        assert!(matches!(
            error,
            Error::UnsupportedCrateSource { name, .. } if name == "custom"
        ));
    }

    #[test]
    fn a_registry_crate_without_a_checksum_is_refused() {
        let lock = "\
[[package]]
name = \"unchecked\"
version = \"0.1.0\"
source = \"registry+https://github.com/rust-lang/crates.io-index\"
";

        let error = crates_in(lock, Path::new("Cargo.lock")).unwrap_err();

        assert!(matches!(
            error,
            Error::MissingChecksum { name, version } if name == "unchecked" && version == "0.1.0"
        ));
    }
}
