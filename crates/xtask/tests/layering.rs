use xtask::{
    layering::{Allowed, Stray, strays},
    manifests::Workspace,
};

use crate::{CORE_MANIFEST, ROOT_MANIFEST, VK_MANIFEST, sound, workspace};

const ALLOWED: Allowed<'static> = &[
    (
        "vibeterm",
        &[
            "vibeterm-config",
            "vibeterm-core",
            "vibeterm-font",
            "vibeterm-image",
            "vibeterm-pty",
            "vibeterm-render",
            "vibeterm-theme",
            "vibeterm-ui",
            "vibeterm-vk",
            "vibeterm-vt",
            "vibeterm-wayland",
        ],
    ),
    (
        "vibeterm-render",
        &[
            "vibeterm-core",
            "vibeterm-font",
            "vibeterm-image",
            "vibeterm-theme",
            "vibeterm-ui",
            "vibeterm-vk",
            "vibeterm-vt",
        ],
    ),
    (
        "vibeterm-ui",
        &["vibeterm-config", "vibeterm-core", "vibeterm-theme"],
    ),
    ("vibeterm-vt", &["vibeterm-core", "vibeterm-image"]),
    ("vibeterm-config", &["vibeterm-core"]),
    ("vibeterm-font", &["vibeterm-core"]),
    ("vibeterm-image", &["vibeterm-core"]),
    ("vibeterm-pty", &["vibeterm-core"]),
    ("vibeterm-theme", &["vibeterm-core"]),
    ("vibeterm-vk", &["vibeterm-core"]),
    ("vibeterm-wayland", &["vibeterm-core"]),
    ("vibeterm-core", &[]),
    ("xtask", &[]),
];
const SMALL: Allowed<'static> = &[("vibeterm-core", &[]), ("vibeterm-vk", &["vibeterm-core"])];

#[test]
fn no_crate_reaches_one_the_graph_keeps_from_it() {
    let workspace = Workspace::read(&crate::root()).expect("the workspace's manifests");

    let found: Vec<String> = strays(&workspace, ALLOWED)
        .iter()
        .map(ToString::to_string)
        .collect();

    assert!(
        found.is_empty(),
        "the crate graph is broken:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_graph_reaches_only_crates_it_places() {
    let placed: Vec<&str> = ALLOWED.iter().map(|(placed, _)| *placed).collect();

    for (from, reachable) in ALLOWED {
        for to in *reachable {
            assert!(
                placed.contains(to),
                "{from} may reach {to}, which the graph does not place"
            );
            assert_ne!(from, to);
        }
    }
}

#[test]
fn nothing_below_the_renderer_reaches_the_gpu() {
    for (from, reachable) in ALLOWED {
        let is_above = ["vibeterm", "vibeterm-render"].contains(from);

        assert!(is_above || !reachable.contains(&"vibeterm-vk"), "{from}");
    }
}

#[test]
fn an_allowed_edge_and_a_crate_from_outside_both_pass() {
    assert_eq!(strays(&sound(), SMALL), []);
}

#[test]
fn an_edge_outside_the_graph_is_refused_whatever_table_declares_it() {
    let tables = [
        "dependencies",
        "dev-dependencies",
        "build-dependencies",
        "target.'cfg(unix)'.dependencies",
    ];

    for table in tables {
        let core = format!("{CORE_MANIFEST}\n[{table}]\nvibeterm-vk.workspace = true\n")
            .replace("[dependencies]\nthiserror.workspace = true\n\n", "");

        assert_eq!(
            strays(&workspace(ROOT_MANIFEST, &core, VK_MANIFEST), SMALL),
            [Stray::Edge {
                from: "vibeterm-core".to_owned(),
                to: "vibeterm-vk".to_owned(),
            }],
            "{table}"
        );
    }
}

#[test]
fn an_edge_to_a_crate_reached_under_another_name_is_refused() {
    let alias = "gpu = { package = \"vibeterm-vk\", path = \"../vibeterm-vk\" }\n";
    let shared = ROOT_MANIFEST.replace(
        "[workspace.dependencies]\n",
        "[workspace.dependencies]\ngpu = { package = \"vibeterm-vk\", path = \"crates/vibeterm-vk\" }\n",
    );

    for (root, declared) in [
        (ROOT_MANIFEST, alias),
        (shared.as_str(), "gpu.workspace = true\n"),
    ] {
        let core =
            CORE_MANIFEST.replace("[dependencies]\n", &format!("[dependencies]\n{declared}"));

        assert_eq!(
            strays(&workspace(root, &core, VK_MANIFEST), SMALL),
            [Stray::Edge {
                from: "vibeterm-core".to_owned(),
                to: "vibeterm-vk".to_owned(),
            }],
            "{declared}"
        );
    }
}

#[test]
fn a_member_the_graph_does_not_place_is_refused() {
    let without_vk: Allowed<'static> = &[("vibeterm-core", &[])];

    assert_eq!(
        strays(&sound(), without_vk),
        [Stray::Unplanned {
            member: "vibeterm-vk".to_owned(),
        }]
    );
}

#[test]
fn a_crate_the_graph_places_that_is_not_built_is_refused() {
    let with_one_more: Allowed<'static> = &[
        ("vibeterm-core", &[]),
        ("vibeterm-vk", &["vibeterm-core"]),
        ("vibeterm-win32", &[]),
    ];

    assert_eq!(
        strays(&sound(), with_one_more),
        [Stray::Unbuilt {
            planned: "vibeterm-win32".to_owned(),
        }]
    );
}
