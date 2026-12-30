use xtask::{
    source,
    workflows::{Loose, loose_actions},
};

const WORKFLOWS: &str = ".github";

#[test]
fn every_action_of_the_workflows_is_held_to_a_whole_version() {
    let folder = crate::root().join(WORKFLOWS);
    let files = source::files_under(&[folder], &[]).expect("the workflows");

    let found: Vec<String> = files
        .iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "yml" || extension == "yaml")
        })
        .flat_map(|path| {
            let text = source::read(path).expect("a workflow");

            loose_actions(&text)
                .into_iter()
                .map(move |loose| format!("{}:{} {}", path.display(), loose.line, loose.action))
        })
        .collect();

    assert!(
        found.is_empty(),
        "actions held to less than a whole version:\n{}",
        found.join("\n")
    );
}

#[test]
fn an_action_held_to_part_of_a_version_to_a_branch_or_to_nothing_is_found() {
    for action in [
        "actions/upload-artifact@v7",
        "actions/upload-artifact@v7.0",
        "actions/upload-artifact@main",
        "actions/upload-artifact@v7.0.x",
        "actions/upload-artifact@v7..2",
        "actions/upload-artifact@0123abc",
        "actions/upload-artifact",
        "\"actions/upload-artifact@v7\"",
    ] {
        let workflow = format!("steps:\n  - uses: {action}\n");

        assert_eq!(
            loose_actions(&workflow),
            [Loose {
                line: 2,
                action: action.trim_matches('"').to_owned(),
            }],
            "{action}"
        );
    }
}

#[test]
fn a_whole_version_a_commit_and_a_local_path_hold() {
    let workflow = "\
jobs:
  packages:
    uses: ./.github/workflows/packages.yml
  other:
    steps:
      - uses: actions/checkout@v7.0.1
      - name: By its commit
        uses: actions/checkout@0123456789abcdef0123456789abcdef01234567
      - run: echo uses
";

    assert_eq!(loose_actions(workflow), []);
}
