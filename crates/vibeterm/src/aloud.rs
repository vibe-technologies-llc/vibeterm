use std::{
    hash::{DefaultHasher, Hash, Hasher},
    time::Duration,
};

use accesskit::{
    Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Live, Node,
    NodeId, Role, TextPosition, TextSelection, Toggled, TreeId, TreeInfo, TreeUpdate,
};
use accesskit_unix::Adapter;
use vibeterm_ui::{Aloud, Kind, PaneId, TabId};
use vibeterm_vt::ScreenAloud;

use crate::news::{Herald, News};

pub const EVERY: Duration = Duration::from_millis(100);

const ROOT: NodeId = NodeId(0);

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Named<'a> {
    Tabs,
    Tab(TabId),
    Pane(PaneId),
    Line(PaneId, u64),
    Message,
    Over(&'a str),
    Control(&'a str, &'a str, Kind),
    TextOf(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneAloud {
    pub pane: PaneId,
    pub name: String,
    pub screen: ScreenAloud,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub title: String,
    pub tabs: Vec<(TabId, String)>,
    pub tab: TabId,
    pub panes: Vec<PaneAloud>,
    pub pane: PaneId,
    pub over: Option<Aloud>,
    pub message: Option<String>,
}

pub struct Voice {
    adapter: Adapter,
    told: Option<Told>,
}

struct Listener(Herald);

impl ActivationHandler for Listener {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.tell(News::IsHeard(true));
        None
    }
}

impl DeactivationHandler for Listener {
    fn deactivate_accessibility(&mut self) {
        self.0.tell(News::IsHeard(false));
    }
}

impl ActionHandler for Listener {
    fn do_action(&mut self, request: ActionRequest) {
        if matches!(request.action, Action::Click | Action::Focus) {
            self.0.tell(News::AskedFor(request.target_node.0));
        }
    }
}

impl Voice {
    pub fn new(herald: &Herald) -> Self {
        let listener = || Listener(herald.clone());

        Self {
            adapter: Adapter::new(listener(), listener(), listener()),
            told: None,
        }
    }

    pub fn hear_anew(&mut self) {
        self.told = None;
    }

    pub fn focus(&mut self, is_focused: bool) {
        self.adapter.update_window_focus_state(is_focused);
    }

    pub fn tell(&mut self, told: Told) {
        if self.told.as_ref() == Some(&told) {
            return;
        }

        self.adapter.update_if_active(|| told.tree());
        self.told = Some(told);
    }
}

impl Named<'_> {
    pub fn is(self, id: u64) -> bool {
        id_of(self).0 == id
    }
}

impl Told {
    fn tree(&self) -> TreeUpdate {
        let mut nodes = Vec::new();
        let mut root = named(Role::Window, &self.title);
        let mut tabs = named(Role::TabList, "Tabs");

        for (id, title) in &self.tabs {
            let mut tab = named(Role::Tab, title);

            tab.set_selected(*id == self.tab);
            tab.add_action(Action::Click);
            tabs.push_child(id_of(Named::Tab(*id)));
            nodes.push((id_of(Named::Tab(*id)), tab));
        }

        root.push_child(id_of(Named::Tabs));
        nodes.push((id_of(Named::Tabs), tabs));

        for pane in &self.panes {
            root.push_child(id_of(Named::Pane(pane.pane)));
            pane.add_to(&mut nodes);
        }

        let mut focus = id_of(Named::Pane(self.pane));

        if let Some(over) = &self.over {
            let group = id_of(Named::Over(&over.within));

            focus = id_of(Named::Control(&over.within, &over.name, over.kind));
            root.push_child(group);

            let mut around = named(Role::Group, &over.within);

            around.push_child(focus);
            nodes.push((group, around));
            add(over, focus, &mut nodes);
        }

        if let Some(message) = &self.message {
            let mut told = named(Role::Status, message);

            told.set_live(Live::Polite);
            root.push_child(id_of(Named::Message));
            nodes.push((id_of(Named::Message), told));
        }

        if !nodes.iter().any(|(id, _)| *id == focus) {
            focus = ROOT;
        }

        nodes.push((ROOT, root));

        TreeUpdate {
            nodes,
            tree: Some(TreeInfo::new(ROOT)),
            tree_id: TreeId::ROOT,
            focus,
        }
    }
}

impl PaneAloud {
    fn add_to(&self, nodes: &mut Vec<(NodeId, Node)>) {
        let mut terminal = named(Role::Terminal, &self.name);
        let last = self.screen.lines.len().saturating_sub(1);
        let line_id = |number: u64| id_of(Named::Line(self.pane, number));

        terminal.add_action(Action::Focus);

        for (place, line) in self.screen.lines.iter().enumerate() {
            let id = line_id(line.number);

            terminal.push_child(id);
            nodes.push((id, written(&line.letters, place < last)));
        }

        let caret = self.screen.caret.and_then(|caret| {
            let line = self.screen.lines.get(caret.line)?;

            Some(TextPosition {
                node: line_id(line.number),
                character_index: caret.letter,
            })
        });

        if let Some(caret) = caret {
            terminal.set_text_selection(TextSelection {
                anchor: caret,
                focus: caret,
            });
        }

        nodes.push((id_of(Named::Pane(self.pane)), terminal));
    }
}

fn add(over: &Aloud, id: NodeId, nodes: &mut Vec<(NodeId, Node)>) {
    let role = match over.kind {
        Kind::Button => Role::Button,
        Kind::Switch { .. } => Role::Switch,
        Kind::Item => Role::ListItem,
        Kind::Entry => Role::TextInput,
    };
    let mut node = named(role, &over.name);

    if !over.about.is_empty() {
        node.set_description(over.about.as_str());
    }

    if let Kind::Switch { is_on } = over.kind {
        node.set_toggled(Toggled::from(is_on));
    }

    if over.kind == Kind::Entry {
        let letters: Vec<String> = over.text.chars().map(String::from).collect();
        let text = id_of(Named::TextOf(id.0));

        let end = TextPosition {
            node: text,
            character_index: letters.len(),
        };

        node.push_child(text);
        node.set_text_selection(TextSelection {
            anchor: end,
            focus: end,
        });
        nodes.push((text, written(&letters, false)));
    }

    nodes.push((id, node));
}

fn written(letters: &[String], ends: bool) -> Node {
    let mut line = Node::new(Role::TextRun);
    let end = ends.then_some("\n");
    let letters = || letters.iter().map(String::as_str).chain(end);
    let is_blank = |letter: &str| letter.trim().is_empty();

    let starts = letters()
        .zip(letters().skip(1))
        .enumerate()
        .filter(|(_, (before, letter))| is_blank(before) && !is_blank(letter))
        .filter_map(|(place, _)| u8::try_from(place + 1).ok());

    line.set_value(letters().collect::<String>());
    line.set_character_lengths(
        letters()
            .map(|letter| u8::try_from(letter.len()).unwrap_or(u8::MAX))
            .collect::<Vec<_>>(),
    );
    line.set_word_starts(starts.collect::<Vec<_>>());
    line
}

fn named(role: Role, label: &str) -> Node {
    let mut node = Node::new(role);

    node.set_label(label);
    node
}

fn id_of(what: Named<'_>) -> NodeId {
    let mut hasher = DefaultHasher::new();

    what.hash(&mut hasher);
    NodeId(hasher.finish().max(1))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use accesskit::{NodeId, Role, TreeUpdate};
    use vibeterm_ui::{PaneId, TabId};
    use vibeterm_vt::{Caret, LineAloud, ScreenAloud};

    use super::{Named, PaneAloud, ROOT, Told, id_of};

    fn told(lines: &[&str], caret: Caret) -> Told {
        let pane = PaneId::another();
        let tab = TabId::another();

        Told {
            title: "vim".to_owned(),
            tabs: vec![(tab, "vim".to_owned())],
            tab,
            panes: vec![PaneAloud {
                pane,
                name: "vim".to_owned(),
                screen: ScreenAloud {
                    lines: (40..)
                        .zip(lines)
                        .map(|(number, line)| LineAloud {
                            number,
                            letters: line.chars().map(String::from).collect(),
                        })
                        .collect(),
                    caret: Some(caret),
                },
            }],
            pane,
            over: None,
            message: None,
        }
    }

    fn node(tree: &TreeUpdate, id: NodeId) -> &accesskit::Node {
        let (_, node) = tree.nodes.iter().find(|(node, _)| *node == id).unwrap();

        node
    }

    #[test]
    fn a_terminal_is_read_line_by_line_with_the_caret_where_the_cursor_is() {
        let told = told(&["$ ls  über", "x"], Caret { line: 1, letter: 1 });
        let tree = told.tree();
        let terminal = node(&tree, tree.focus);

        assert_eq!(terminal.role(), Role::Terminal);

        let [first, second] = terminal.children() else {
            panic!("two lines are two runs");
        };
        let line = node(&tree, *first);

        assert_eq!(line.value(), Some("$ ls  über\n"));
        assert_eq!(line.character_lengths(), [1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1]);
        assert_eq!(line.word_starts(), [2, 6]);

        let caret = terminal.text_selection().unwrap().focus;

        assert_eq!((caret.node, caret.character_index), (*second, 1));
    }

    #[test]
    fn no_two_things_told_of_share_an_id() {
        let panes: Vec<PaneId> = (0..40).map(|_| PaneId::another()).collect();
        let tabs = (0..40).map(|_| Named::Tab(TabId::another()));
        let lines = panes
            .iter()
            .flat_map(|pane| (0..80).map(|number| Named::Line(*pane, number)));

        let ids: Vec<u64> = tabs
            .chain(panes.iter().map(|pane| Named::Pane(*pane)))
            .chain(lines)
            .map(|named| id_of(named).0)
            .collect();
        let distinct: HashSet<u64> = ids.iter().copied().collect();

        assert_eq!(distinct.len(), ids.len());
    }

    #[test]
    fn every_node_told_of_is_the_root_or_somebodys_child() {
        let mut told = told(&["$"], Caret { line: 0, letter: 1 });

        told.message = Some("Copied".to_owned());

        let tree = told.tree();
        let children: Vec<NodeId> = tree
            .nodes
            .iter()
            .flat_map(|(_, node)| node.children().to_vec())
            .collect();

        for (id, _) in &tree.nodes {
            assert!(*id == ROOT || children.contains(id));
        }

        assert_eq!(children.len() + 1, tree.nodes.len());
        assert_eq!(tree.focus, id_of(Named::Pane(told.pane)));
    }
}
