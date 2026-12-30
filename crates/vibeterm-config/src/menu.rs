use serde::{Deserialize, Serialize};

use crate::Action;

macro_rules! menu_items {
    ($($item:ident $name:literal $label:literal $when:ident $action:expr),* $(,)?) => {
        #[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
        pub enum MenuItem {
            $(#[serde(rename = $name)] $item),*
        }

        impl MenuItem {
            pub const ALL: &'static [Self] = &[$(Self::$item),*];

            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$item => $name),*
                }
            }

            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$item => $label),*
                }
            }

            pub const fn when(self) -> When {
                match self {
                    $(Self::$item => When::$when),*
                }
            }

            pub const fn action(self) -> Option<Action> {
                match self {
                    $(Self::$item => $action),*
                }
            }
        }
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Always,
    OnAThing,
    OnAPath,
    OnAPathThere,
    WithASelection,
    WithACommand,
    OnAHost,
    WhenSplit,
}

impl When {
    pub const fn told(self) -> &'static str {
        match self {
            Self::Always => "",
            Self::OnAThing => "a link or a path",
            Self::OnAPath => "a path",
            Self::OnAPathThere => "a path over ssh",
            Self::WithASelection => "a selection",
            Self::WithACommand => "a command",
            Self::OnAHost => "over ssh",
            Self::WhenSplit => "when split",
        }
    }
}

menu_items! {
    OpenIt "open-it" "Open it" OnAThing None,
    CopyIt "copy-it" "Copy it" OnAThing None,
    ShowInFolder "show-in-folder" "Show in its folder" OnAPath None,
    Download "download" "Download it" OnAPathThere None,
    Copy "copy" "Copy" WithASelection Some(Action::Copy),
    LookUp "look-up" "Look it up on the web" WithASelection None,
    Paste "paste" "Paste" Always Some(Action::Paste),
    SelectAll "select-all" "Select all" Always Some(Action::SelectAll),
    Search "search" "Search the scrollback" Always Some(Action::Search),
    RunAgain "run-again" "Run it again" WithACommand None,
    CopyCommand "copy-command" "Copy the command" WithACommand None,
    CopyOutput "copy-output" "Copy this output" WithACommand None,
    CopyBoth "copy-both" "Copy both as Markdown" WithACommand None,
    SelectOutput "select-output" "Select this output" WithACommand None,
    EditOutput "edit-output" "Open this output in the editor" WithACommand None,
    OpenFolder "open-folder" "Open this folder" Always None,
    CopyFolder "copy-folder" "Copy the folder's path" Always None,
    TabThere "tab-there" "New tab on this host" OnAHost Some(Action::TabThere),
    SplitThere "split-there" "Split onto this host" OnAHost Some(Action::SplitThere),
    BrowseThere "browse-there" "Browse the files on this host" OnAHost None,
    OpenTab "open-tab" "New tab" Always Some(Action::OpenTab),
    SplitRight "split-right" "Split right" Always Some(Action::SplitRight),
    SplitDown "split-down" "Split down" Always Some(Action::SplitDown),
    FillTheTab "fill-the-tab" "Fill the tab" WhenSplit Some(Action::FillTheTab),
    TypeInAll "type-in-all" "Type in every pane" WhenSplit Some(Action::TypeInAll),
    PaneToTab "pane-to-tab" "Move to its own tab" WhenSplit Some(Action::PaneToTab),
    ClosePane "close-pane" "Close the pane" WhenSplit Some(Action::CloseTab),
    ClearScrollback "clear-scrollback" "Clear the scrollback" Always Some(Action::ClearScrollback),
    Settings "settings" "Settings" Always Some(Action::OpenSettings),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Menu {
    pub hides: Vec<MenuItem>,
}

impl MenuItem {
    pub const GROUPS: &'static [&'static [Self]] = &[
        &[
            Self::OpenIt,
            Self::CopyIt,
            Self::ShowInFolder,
            Self::Download,
        ],
        &[Self::Copy, Self::LookUp],
        &[Self::Paste, Self::SelectAll, Self::Search],
        &[
            Self::RunAgain,
            Self::CopyCommand,
            Self::CopyOutput,
            Self::CopyBoth,
            Self::SelectOutput,
            Self::EditOutput,
        ],
        &[Self::OpenFolder, Self::CopyFolder],
        &[
            Self::TabThere,
            Self::SplitThere,
            Self::BrowseThere,
            Self::OpenTab,
            Self::SplitRight,
            Self::SplitDown,
        ],
        &[
            Self::FillTheTab,
            Self::TypeInAll,
            Self::PaneToTab,
            Self::ClosePane,
        ],
        &[Self::ClearScrollback, Self::Settings],
    ];
}

impl Menu {
    pub const LEFT_OUT_OF_A_SHORT_ONE: &'static [MenuItem] = &[
        MenuItem::ShowInFolder,
        MenuItem::LookUp,
        MenuItem::SelectAll,
        MenuItem::CopyCommand,
        MenuItem::CopyBoth,
        MenuItem::SelectOutput,
        MenuItem::EditOutput,
        MenuItem::OpenFolder,
        MenuItem::CopyFolder,
        MenuItem::SplitThere,
        MenuItem::TypeInAll,
        MenuItem::PaneToTab,
        MenuItem::ClearScrollback,
    ];

    pub fn offers(&self, item: MenuItem) -> bool {
        !self.hides.contains(&item)
    }
}

#[cfg(test)]
mod tests {
    use super::MenuItem;
    use crate::Settings;

    #[test]
    fn an_item_is_hidden_by_its_name_and_no_other_is() {
        let settings = Settings::parsed("[menu]\nhides = [\"look-up\", \"select-all\"]\n").unwrap();
        let menu = settings.config.menu;

        for item in MenuItem::ALL {
            let is_hidden = matches!(item, MenuItem::LookUp | MenuItem::SelectAll);

            assert_eq!(menu.offers(*item), !is_hidden, "{}", item.name());
        }

        assert!(Settings::parsed("[menu]\nhides = [\"no-such-item\"]\n").is_err());
    }

    #[test]
    fn every_item_is_in_one_group_in_the_order_they_are_listed() {
        assert_eq!(MenuItem::GROUPS.concat(), MenuItem::ALL);
    }

    #[test]
    fn an_item_is_written_as_it_is_named() {
        for item in MenuItem::ALL {
            let written = toml::Value::try_from(item).unwrap();

            assert_eq!(written.as_str(), Some(item.name()));
        }
    }
}
