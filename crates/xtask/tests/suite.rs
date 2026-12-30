mod comments;
mod layering;
mod manifests;
mod packages;
mod processor;
mod rules;
mod trained;
mod workflows;

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use xtask::manifests::{Manifest, Workspace};

const ROOT_MANIFEST: &str = "\
[workspace]
resolver = \"3\"
members = [\"crates/vibeterm-core\", \"crates/vibeterm-vk\"]

[workspace.package]
version = \"0.1.0\"
edition = \"2024\"
license = \"AGPL-3.0-or-later\"

[workspace.lints.rust]
unsafe_code = \"forbid\"

[workspace.lints.clippy]
result_large_err = \"deny\"
disallowed_types = \"deny\"

[workspace.dependencies]
thiserror = { version = \"2.0.21\", default-features = false }
vibeterm-core = { version = \"0.1.0\", path = \"crates/vibeterm-core\" }

[profile.release]
trim-paths = \"all\"
";
const CORE_MANIFEST: &str = "\
[package]
name = \"vibeterm-core\"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
doctest = false

[dependencies]
thiserror.workspace = true

[lints]
workspace = true
";
const VK_MANIFEST: &str = "\
[package]
name = \"vibeterm-vk\"
version.workspace = true
edition.workspace = true
license.workspace = true

[lib]
doctest = false

[dependencies]
vibeterm-core.workspace = true

[lints.rust]
unsafe_code = \"allow\"

[lints.clippy]
result_large_err = \"deny\"
disallowed_types = \"deny\"
";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root")
}

fn member(folder: &str, text: &str) -> Manifest {
    Manifest::parsed(format!("crates/{folder}/Cargo.toml"), text, true)
        .expect("a member's manifest")
}

fn sound() -> Workspace {
    workspace(ROOT_MANIFEST, CORE_MANIFEST, VK_MANIFEST)
}

fn workspace(root: &str, core: &str, vk: &str) -> Workspace {
    Workspace {
        root: Manifest::parsed("Cargo.toml", root, false).expect("the root manifest"),
        members: vec![member("vibeterm-core", core), member("vibeterm-vk", vk)],
        folders: BTreeSet::from(["vibeterm-core".to_owned(), "vibeterm-vk".to_owned()]),
    }
}
