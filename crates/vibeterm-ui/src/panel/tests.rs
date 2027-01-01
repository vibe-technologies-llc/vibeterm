use vibeterm_config::{Action, Bell, Change, Config, Menu, MenuItem, Said, Settings, TabsAt};
use vibeterm_core::{Key, KeyEvent, Modifiers};
use vibeterm_theme::{Catalog, Theme};

use super::{Around, Asked, Doing, Panel, Section, Told, fields::Control};
use crate::{
    Chrome, ChromeLook, Measure, Rect, Room, Shape, Sketch, Tabs, TextField, Wear, contrast,
};

const WINDOW: Rect = Rect::new(0.0, 0.0, 1140.0, 680.0);

struct Stand {
    config: Config,
    themes: Vec<(String, Theme)>,
    families: Vec<String>,
    measure: Measure,
}

impl Stand {
    fn new() -> Self {
        let catalog = Catalog::shipped();
        Self {
            config: Config::default(),
            themes: catalog
                .names()
                .map(|name| (name.to_owned(), catalog.theme(name).unwrap().clone()))
                .collect(),
            families: ["Iosevka", "Mono One", "Mono Two"]
                .map(str::to_owned)
                .to_vec(),
            measure: Measure::like(1.0, 8.0, 17.0),
        }
    }

    fn around(&self) -> Around<'_> {
        self.around_in(WINDOW)
    }

    fn around_in(&self, window: Rect) -> Around<'_> {
        let look = ChromeLook {
            has_the_settings: true,
            can_maximize: true,
            can_minimize: true,
            ..ChromeLook::default()
        };
        let tabs = Tabs::with_one("one".to_owned());

        let chrome = Chrome::laid_out(&tabs, window, &self.measure, look);

        Around {
            room: Room::within(Some(&chrome), window, chrome.body, TabsAt::Top),
            told: Told {
                config: &self.config,
                themes: &self.themes,
                theme: &self.themes[0].1,
                families: &self.families,
                interface_families: &self.families,
                is_dark: true,
                held: &[],
            },
            measure: &self.measure,
        }
    }

    fn take(&mut self, asked: &[Asked]) {
        let mut text = toml::to_string(&self.config).unwrap();

        for asked in asked {
            let Asked::Change(change) = asked else {
                continue;
            };

            text = change.made_to(&text).unwrap();
        }

        let settings = Settings::parsed(&text).unwrap();

        assert_eq!(settings.strangers, []);

        self.config = settings.config;
    }

    fn press(&self, panel: &mut Panel, key: Key) -> Vec<Asked> {
        self.press_with(panel, key, Modifiers::NONE)
    }

    fn press_with(&self, panel: &mut Panel, key: Key, held: Modifiers) -> Vec<Asked> {
        let text = match key {
            Key::Letter(letter) if held.is_empty() => letter.to_string(),
            _ => String::new(),
        };
        let event = KeyEvent {
            text,
            ..KeyEvent::pressed(key, held)
        };

        panel.typed(&event, &self.around())
    }

    fn write(&self, panel: &mut Panel, text: &str) {
        for letter in text.chars() {
            assert_eq!(self.press(panel, Key::Letter(letter)), []);
        }
    }

    fn place(&self, panel: &Panel, key: &str) -> usize {
        panel
            .fields(&self.around())
            .iter()
            .position(|field| field.key == key)
            .unwrap()
    }

    fn keys(&self, panel: &Panel) -> Vec<String> {
        panel
            .fields(&self.around())
            .into_iter()
            .map(|field| field.key)
            .collect()
    }

    fn panel(&self) -> Panel {
        Panel::default()
    }

    fn panel_at(&self, section: Section) -> Panel {
        let mut panel = self.panel();

        panel.go_to(section);
        panel
    }

    fn panel_on(&self, key: &str) -> Panel {
        let around = self.around();
        let section = super::fields::all(&around.told)
            .into_iter()
            .find(|field| field.key == key)
            .map_or(Section::Appearance, |field| field.section);
        let mut panel = self.panel_at(section);

        panel.focused = Some(self.place(&panel, key));
        panel.show_the_focused(&around);
        panel
    }

    fn middle_of_control(&self, panel: &Panel, key: &str) -> (f32, f32) {
        let around = self.around();
        let page = panel.page(&panel.fields(&around), &around);
        let control = page.items[self.place(panel, key)].control;

        (
            control.x + control.width / 2.0,
            control.y + control.height / 2.0,
        )
    }
}

#[test]
fn every_control_says_what_the_settings_file_can_hold() {
    let mut stand = Stand::new();

    let made = stand.config.clone();

    for section in Section::ALL {
        let count = stand.panel_at(section).fields(&stand.around()).len();

        for place in 0..count {
            for key in [Key::Left, Key::Right, Key::Enter, Key::Delete] {
                let mut panel = stand.panel_at(section);

                panel.focused = Some(place);

                let asked = stand.press(&mut panel, key);

                stand.take(&asked);
                stand.config = made.clone();
            }
        }
    }
}

#[test]
fn every_setting_is_reached_by_the_keyboard_and_seen_when_it_is() {
    let stand = Stand::new();

    let around = stand.around();
    let mut reached = std::collections::BTreeSet::new();

    for section in Section::ALL {
        let mut panel = stand.panel_at(section);

        for _ in 0..120 {
            stand.press(&mut panel, Key::Down);

            let fields = panel.fields(&around);
            let Some(place) = panel.focused else {
                continue;
            };
            let page = panel.page(&fields, &around);

            let item = page.items[place];
            let shown = if panel.is_among_the_cards {
                page.cards_of(place).rect(panel.card)
            } else {
                item.row
            };

            assert!(
                shown.y >= page.view.y - 0.5 && shown.bottom() <= page.view.bottom() + 0.5,
                "{}: {shown:?} in {:?}",
                fields[place].key,
                page.view
            );

            reached.insert(fields[place].key.clone());
        }
    }

    let missing: Vec<String> = super::fields::all(&around.told)
        .into_iter()
        .filter(|field| field.section != Section::Keys)
        .map(|field| field.key)
        .filter(|key| !reached.contains(key))
        .collect();

    assert_eq!(missing, Vec::<String>::new());
}

#[test]
fn a_setting_is_found_by_a_word_of_it_and_escape_shows_all_again() {
    let stand = Stand::new();

    let mut panel = stand.panel_at(Section::Text);

    stand.write(&mut panel, "opac");

    assert_eq!(stand.keys(&panel), ["window.opacity"]);
    assert_eq!(stand.press(&mut panel, Key::Escape), []);
    assert!(stand.keys(&panel).len() > 1);
    assert_eq!(stand.press(&mut panel, Key::Escape), [Asked::Leave]);

    stand.write(&mut panel, "dracula");

    let fields = panel.fields(&stand.around());

    assert!(matches!(&fields[0].control, Control::Themes(names) if names.len() == 1));

    stand.write(&mut panel, " no such thing");

    assert_eq!(stand.keys(&panel), Vec::<String>::new());

    panel.draw(
        &stand.around(),
        &mut Sketch::new(&Wear::of(&stand.themes[0].1), &stand.measure),
    );
}

#[test]
fn an_action_is_found_by_striking_its_keys() {
    let stand = Stand::new();

    let mut panel = stand.panel();
    let held = Modifiers::CONTROL | Modifiers::SHIFT;

    stand.press_with(&mut panel, Key::Letter('f'), held);

    assert_eq!(stand.keys(&panel), ["keys.search"]);

    stand.press(&mut panel, Key::Escape);

    assert!(!panel.is_seeking());
}

#[test]
fn nothing_of_the_settings_is_drawn_outside_their_room() {
    let stand = Stand::new();
    let around = stand.around_in(Rect::new(0.0, 0.0, 580.0, 260.0));
    let wear = Wear::of(&stand.themes[0].1);

    let mut sketch = Sketch::new(&wear, &stand.measure);

    stand.panel().draw(&around, &mut sketch);

    let body = around.room.body;
    let mut clip = None;

    for shape in &sketch.shapes {
        match shape {
            Shape::ClipTo(to) => clip = *to,

            Shape::Fill { .. } | Shape::Text { .. } => {
                let within = clip.expect("drawn with no bounds");

                assert!(within.y >= body.y && within.bottom() <= body.bottom());
            }

            _ => {}
        }
    }
}

#[test]
fn several_strokes_are_shown_kept_and_found_by_the_first() {
    let mut stand = Stand::new();

    stand.config.keys = toml::from_str("search = [\"ctrl+a>c\", \"f3\"]\n").unwrap();

    let mut panel = stand.panel();

    stand.press_with(&mut panel, Key::Letter('a'), Modifiers::CONTROL);

    assert_eq!(stand.keys(&panel), ["keys.search"]);

    let around = stand.around();
    let fields = panel.fields(&around);
    let shown = fields[0].control.shown();

    assert_eq!(shown, "ctrl+a>c  f3");

    stand.take(&[Asked::Change(Change::of("cursor.blink", Said::Yes(true)))]);

    assert_eq!(
        stand.config.keys.of(Action::Search),
        ["ctrl+a>c", "f3"].map(|bound| bound.parse().unwrap())
    );

    stand.press(&mut panel, Key::Escape);
    stand.press_with(&mut panel, Key::Letter('c'), Modifiers::CONTROL);

    assert_eq!(stand.keys(&panel), Vec::<String>::new());
}

#[test]
fn a_click_does_what_it_is_on() {
    let mut stand = Stand::new();

    let mut panel = stand.panel_on("cursor.blink");

    let (x, y) = stand.middle_of_control(&panel, "cursor.blink");

    let asked = panel.pressed(x, y, &stand.around());

    assert!(!asked.is_empty());

    stand.take(&asked);

    assert!(stand.config.cursor.blink);

    let around = stand.around();
    let page = panel.page(&panel.fields(&around), &around);

    let Some((_, font)) = page
        .nav
        .sections
        .iter()
        .find(|(section, _)| *section == Section::Text)
    else {
        panic!("the font is not to be gone to");
    };

    panel.pressed(font.x + 3.0, font.y + 3.0, &around);

    let page = panel.page(&panel.fields(&around), &around);
    let place = stand.place(&panel, "font.family");

    let family = page.items[place].row;

    assert!(family.y >= page.view.y && family.bottom() <= page.view.bottom());
}

#[test]
fn the_opacity_follows_the_pointer_until_it_lets_go() {
    let mut stand = Stand::new();

    let mut panel = stand.panel_on("window.opacity");

    let around = stand.around();
    let page = panel.page(&panel.fields(&around), &around);
    let control = page.items[stand.place(&panel, "window.opacity")].control;
    let track = super::track_of(control, &stand.measure);
    let y = control.y + control.height / 2.0;

    assert!(panel.is_a_slider_at(track.x + track.width / 2.0, y, &around));
    assert!(!panel.is_a_slider_at(page.items[0].row.x + 1.0, page.view.y + 1.0, &around));

    let asked = panel.pressed(track.x + track.width / 2.0, y, &around);

    assert!(panel.is_sliding());

    stand.take(&asked);

    let half = stand.config.window.opacity.of_one();

    assert!((0.5..=0.6).contains(&half), "{half}");

    let asked = panel.slid(track.x - 400.0, &stand.around());

    stand.take(&asked);

    assert_eq!(stand.config.window.opacity.of_one(), 0.1);

    assert_eq!(panel.let_go(&stand.around()), []);

    assert_eq!(panel.slid(track.x, &stand.around()), []);
}

#[test]
fn a_theme_worn_by_day_or_by_night_takes_the_place_of_its_kind() {
    let mut stand = Stand::new();

    stand.take(&[Asked::Change(Change::of(
        "theme",
        Said::Themes {
            dark: "dracula".to_owned(),
            light: "vibe-light".to_owned(),
        },
    ))]);

    let place = |name: &str| {
        stand
            .themes
            .iter()
            .position(|(known, _)| known == name)
            .unwrap()
    };
    let nord = super::worn(place("nord"), &stand.around().told).unwrap();
    let latte = super::worn(place("catppuccin-latte"), &stand.around().told).unwrap();

    stand.take(&[nord]);

    assert_eq!(stand.config.theme.named(true), "nord");
    assert_eq!(stand.config.theme.named(false), "vibe-light");

    stand.take(&[latte]);

    assert_eq!(stand.config.theme.named(false), "catppuccin-latte");
}

#[test]
fn the_sections_stay_within_the_settings_in_a_narrow_window() {
    let stand = Stand::new();

    let around = stand.around_in(Rect::new(0.0, 0.0, 420.0, 600.0));
    let panel = stand.panel();

    let page = panel.page(&panel.fields(&around), &around);

    for (section, rect) in &page.nav.sections {
        assert!(
            rect.x >= 0.0 && rect.right() <= page.whole.right(),
            "{section:?} at {rect:?}"
        );
    }
}

#[test]
fn a_family_is_found_by_typing_and_a_key_is_bound_by_pressing_it() {
    let mut stand = Stand::new();

    let mut panel = stand.panel_at(Section::Text);

    stand.write(&mut panel, "mono two");
    stand.press(&mut panel, Key::Enter);

    let asked = stand.press(&mut panel, Key::Enter);

    stand.take(&asked);

    assert_eq!(stand.config.font.family.as_deref(), Some("Mono Two"));

    let mut panel = stand.panel_at(Section::Keys);

    panel.focused = Some(stand.place(&panel, "keys.copy"));
    stand.press(&mut panel, Key::Enter);

    assert!(panel.is_typing());

    let asked = stand.press(&mut panel, Key::Function(9));

    stand.take(&asked);

    let bound: Vec<String> = stand
        .config
        .keys
        .of(Action::Copy)
        .iter()
        .map(ToString::to_string)
        .collect();

    assert_eq!(bound, ["f9"]);
}

#[test]
fn what_is_sought_is_selected_and_replaced_by_the_keys() {
    let stand = Stand::new();
    let around = stand.around();
    let mut panel = stand.panel_on("font.size");

    panel.seek_nothing();
    panel.take_text("line spacing");

    let mut press = |key: Key, held: Modifiers| {
        assert!(
            panel
                .typed(&KeyEvent::pressed(key, held), &around)
                .is_empty()
        );
        panel.typed_in().selected_text().map(str::to_owned)
    };
    let both = Modifiers::CONTROL | Modifiers::SHIFT;

    assert_eq!(press(Key::Left, both).as_deref(), Some("spacing"));
    assert_eq!(press(Key::Left, Modifiers::NONE), None);
    assert_eq!(press(Key::Home, Modifiers::SHIFT).as_deref(), Some("line "));
    assert_eq!(
        press(Key::Letter('a'), Modifiers::CONTROL).as_deref(),
        Some("line spacing")
    );

    panel.take_text("cursor");

    assert_eq!(panel.typed_in().text, "cursor");
}

#[test]
fn every_field_of_the_settings_takes_the_keys_by_grapheme() {
    let stand = Stand::new();
    let written = || TextField::with("ae\u{301}");

    let kinds = [
        (
            "a setting written",
            Some(Doing::Text {
                key: "shell.program".to_owned(),
                field: written(),
            }),
        ),
        (
            "a list searched",
            Some(Doing::List {
                key: "font.family".to_owned(),
                typed: written(),
                at: 0,
                scrolled: None,
            }),
        ),
        (
            "a number written",
            Some(Doing::Number {
                key: "font.weight".to_owned(),
                typed: written(),
            }),
        ),
        ("the fonts searched", Some(Doing::Fonts)),
        ("the settings searched", None),
    ];

    for (name, doing) in kinds {
        let mut panel = stand.panel_at(Section::Text);

        panel.doing = doing;
        panel.fonts = written();
        panel.seek = written();

        stand.press(&mut panel, Key::Backspace);

        assert_eq!(panel.typed_in().text, "a", "{name}");
    }
}

#[test]
fn a_setting_changed_can_be_put_back_as_it_is_made() {
    let mut stand = Stand::new();

    stand.take(&[Asked::Change(Change::of("font.size", Said::Fraction(20.0)))]);

    let mut panel = stand.panel_on("font.size");

    let around = stand.around();
    let page = panel.page(&panel.fields(&around), &around);
    let undo = page.items[stand.place(&panel, "font.size")].undo;

    let asked = panel.pressed(undo.x + 5.0, undo.y + 5.0, &around);

    stand.take(&asked);

    assert_eq!(stand.config.font.size, Config::default().font.size);
}

#[test]
fn at_every_size_of_the_window_each_control_is_whole_and_apart_from_the_others() {
    let stand = Stand::new();

    for (width, height) in [(1140.0, 680.0), (820.0, 520.0), (1900.0, 1000.0)] {
        let around = stand.around_in(Rect::new(0.0, 0.0, width, height));

        for section in Section::ALL {
            let mut panel = stand.panel();

            panel.go_to(section);

            let fields = panel.fields(&around);
            let page = panel.page(&fields, &around);
            let shown: Vec<(usize, Rect)> = page
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| item.control.width > 0.0)
                .map(|(place, item)| (place, item.control))
                .collect();

            for (nth, (place, control)) in shown.iter().enumerate() {
                let whole = page.whole;

                assert!(
                    control.x >= whole.x && control.right() <= whole.right() + 0.5,
                    "{} at {width}: {control:?} in {whole:?}",
                    fields[*place].key
                );

                for (other, another) in &shown[nth + 1..] {
                    let shared = control.shared_with(another);

                    assert!(
                        shared.width * shared.height < 1.0,
                        "{} lies over {} at {width}",
                        fields[*place].key,
                        fields[*other].key
                    );
                }
            }
        }
    }
}

#[test]
fn whatever_is_written_can_be_read_on_what_is_behind_it() {
    const LEAST: f32 = 4.5;

    let stand = Stand::new();

    for (name, theme) in &stand.themes {
        let wear = Wear::of(theme);

        for section in Section::ALL {
            let mut sketch = Sketch::new(&wear, &stand.measure);
            let mut panel = stand.panel_at(section);

            panel.focused = Some(0);

            let around = stand.around();
            let around = Around {
                told: Told {
                    theme,
                    themes: &[],
                    ..around.told
                },
                ..around
            };

            panel.draw(&around, &mut sketch);

            for shape in &sketch.shapes {
                let Shape::Text {
                    text,
                    tint,
                    behind,
                    size,
                    ..
                } = shape
                else {
                    continue;
                };

                if *size == crate::Size::Terminal {
                    continue;
                }

                let found = contrast(tint.colour, *behind);

                assert!(found >= LEAST, "{name}, {section:?}: {text} has {found}");
            }
        }
    }
}

#[test]
fn a_theme_is_worn_by_a_press_and_never_by_pointing_at_it() {
    let stand = Stand::new();
    let around = stand.around();
    let mut panel = stand.panel_at(Section::Appearance);

    stand.write(&mut panel, "dracula");

    let page = panel.page(&panel.fields(&around), &around);
    let card = page.items[0].cards.rect(0);
    let wear = Wear::of(&stand.themes[0].1);

    let grounds = |panel: &Panel| {
        let mut sketch = Sketch::new(&wear, &stand.measure);

        panel.draw(&around, &mut sketch);
        sketch
            .shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Fill { .. }))
            .count()
    };
    let before = grounds(&panel);

    assert!(panel.point(Some((card.x + 5.0, card.y + 5.0)), &around));
    assert_eq!(grounds(&panel), before);

    let asked = panel.pressed(card.x + 5.0, card.y + 5.0, &around);

    assert_eq!(
        asked,
        [super::changed("theme", Said::Text("dracula".to_owned()))]
    );
}

#[test]
fn a_family_is_seen_before_it_is_chosen() {
    let mut stand = Stand::new();

    let mut panel = stand.panel_at(Section::Text);

    let around = stand.around();
    let fields = panel.fields(&around);

    let families = panel.page(&fields, &around).families.unwrap();
    let second = families.rows.rect(1);
    let seen = |panel: &Panel| panel.lettered(&fields, &around.told);

    assert!(seen(&panel).1);

    panel.point(Some((second.x + 9.0, second.y + 9.0)), &around);

    assert_eq!(
        (&*seen(&panel).0.family, seen(&panel).1),
        ("Mono One", false)
    );

    panel.point(None, &around);

    assert!(seen(&panel).1);

    let asked = panel.pressed(second.x + 9.0, second.y + 9.0, &around);

    stand.take(&asked);

    assert_eq!(stand.config.font.family.as_deref(), Some("Mono One"));
}

#[test]
fn a_size_is_seen_while_it_is_slid_and_chosen_when_it_is_let_go_of() {
    let mut stand = Stand::new();

    let mut panel = stand.panel_at(Section::Text);

    let around = stand.around();
    let fields = panel.fields(&around);

    let page = panel.page(&fields, &around);
    let control = page.items[stand.place(&panel, "font.size")].control;
    let track = super::track_of(control, &stand.measure);

    let asked = panel.pressed(track.right() - 1.0, control.y + 5.0, &around);

    assert_eq!(asked, []);

    let (seen, is_worn) = panel.lettered(&fields, &around.told);

    assert!(seen.points > 30.0 && !is_worn);

    let asked = panel.let_go(&around);

    stand.take(&asked);

    assert_eq!(stand.config.font.size.points(), seen.points);
}

#[test]
fn a_long_list_of_families_is_scrolled_by_itself() {
    let mut stand = Stand::new();

    stand.families = (0..60).map(|nth| format!("Mono {nth}")).collect();

    let mut panel = stand.panel_at(Section::Text);

    let around = stand.around();
    let families = |panel: &Panel| {
        panel
            .page(&panel.fields(&around), &around)
            .families
            .unwrap()
    };
    let within = families(&panel).within;

    panel.scroll(400.0, (within.x + 5.0, within.y + 5.0), true, &around);

    assert_eq!(families(&panel).scrolled, 400.0);
    assert_eq!(panel.scrolled, 0.0);

    for _ in 0..80 {
        panel.typed(&KeyEvent::pressed(Key::Down, Modifiers::NONE), &around);
    }

    let end = families(&panel);
    let row = end.rows.rect(panel.card);

    assert_eq!(panel.card, 59);
    assert!(row.y >= within.y && row.bottom() <= within.bottom() + 0.5);
}

#[test]
fn an_open_list_is_scrolled_and_never_the_page_behind_it() {
    let mut stand = Stand::new();

    stand.families = (0..60).map(|nth| format!("Mono {nth}")).collect();

    let mut panel = stand.panel_on("font.bold");
    let around = stand.around();
    let was_scrolled = panel.scrolled;
    let listed = |panel: &Panel| {
        let fields = panel.fields(&around);

        panel
            .listed(&fields, &panel.page(&fields, &around), &around)
            .unwrap()
    };
    let (x, y) = stand.middle_of_control(&panel, "font.bold");

    panel.pressed(x, y, &around);

    let open = listed(&panel);
    let row = open.rows.rows.rect(2);

    panel.scroll(200.0, (row.x + 9.0, row.y + 9.0), true, &around);

    assert_eq!(listed(&panel).rows.scrolled, 200.0);
    assert_eq!(panel.scrolled, was_scrolled);

    panel.scroll(200.0, (open.whole.x - 40.0, y), true, &around);

    assert_eq!(panel.scrolled, was_scrolled);

    panel.pressed(open.search.x + 9.0, open.search.y + 9.0, &around);
    stand.write(&mut panel, "mono 42");

    let found = listed(&panel);
    let only = found.rows.rows.rect(0);

    assert_eq!((found.rows.rows.count, found.whole), (1, open.whole));
    assert!(panel.point(Some((only.x + 9.0, only.y + 9.0)), &around));

    let asked = panel.pressed(only.x + 9.0, only.y + 9.0, &around);

    assert_eq!(
        asked,
        [super::changed(
            "font.bold",
            Said::Text("Mono 42".to_owned())
        )]
    );
}

#[test]
fn a_font_is_sought_above_the_fonts_and_taken_with_enter() {
    let stand = Stand::new();
    let around = stand.around();
    let mut panel = stand.panel_at(Section::Text);

    let count = stand.keys(&panel).len();
    let search = panel.page(&panel.fields(&around), &around).search.unwrap();

    panel.pressed(search.x + 9.0, search.y + 9.0, &around);
    stand.write(&mut panel, "two");

    let families = panel
        .page(&panel.fields(&around), &around)
        .families
        .unwrap();

    assert_eq!(families.rows.count, 1);
    assert_eq!(stand.keys(&panel).len(), count);
    assert_eq!(
        stand.press(&mut panel, Key::Enter),
        [super::changed(
            "font.family",
            Said::Text("Mono Two".to_owned())
        )]
    );

    assert_eq!(stand.press(&mut panel, Key::Escape), []);
    assert_eq!(stand.press(&mut panel, Key::Escape), []);
    assert_eq!(stand.press(&mut panel, Key::Escape), [Asked::Leave]);
}

#[test]
fn a_step_held_goes_on_and_is_said_once_it_is_let_go_of() {
    let mut stand = Stand::new();

    let mut panel = stand.panel_at(Section::Text);
    let around = stand.around();

    let page = panel.page(&panel.fields(&around), &around);
    let (less, more) = super::steps(page.items[stand.place(&panel, "font.weight")].control);
    let weight = |panel: &Panel| {
        panel
            .lettered(&panel.fields(&around), &around.told)
            .0
            .weight
    };

    assert_eq!(weight(&panel), 400);
    assert_eq!(panel.pressed(more.x + 5.0, more.y + 5.0, &around), []);
    assert_eq!(weight(&panel), 450);

    for _ in 0..3 {
        assert!(panel.step_on(&around));
    }

    assert_eq!(weight(&panel), 600);

    let asked = panel.let_go(&around);

    assert!(!panel.step_on(&around));
    assert_eq!(asked, [super::changed("font.weight", Said::Number(600))]);

    panel.pressed(less.x + 5.0, less.y + 5.0, &around);

    for _ in 0..50 {
        panel.step_on(&around);
    }

    assert_eq!(weight(&panel), 100);

    let asked = panel.let_go(&around);

    stand.take(&asked);

    assert_eq!(stand.config.font.weight.weight(), 100);
}

#[test]
fn a_number_is_written_over_the_one_that_was_there() {
    let stand = Stand::new();
    let around = stand.around();

    for (key, written, wanted) in [
        ("font.weight", "350", Said::Number(350)),
        ("font.weight", "9000", Said::Number(950)),
        ("font.size", "13,25 pt", Said::Fraction(13.25)),
        ("window.opacity", "85", Said::Fraction(0.85)),
        ("window.columns", "142", Said::Number(142)),
    ] {
        let mut panel = stand.panel_on(key);

        let fields = panel.fields(&around);
        let control = panel.page(&fields, &around).items[stand.place(&panel, key)].control;

        let value = match &fields[stand.place(&panel, key)].control {
            Control::Number { is_slid: true, .. } => (control.right() - 9.0, control.y + 9.0),
            _ => stand.middle_of_control(&panel, key),
        };

        assert_eq!(panel.pressed(value.0, value.1, &around), []);

        stand.write(&mut panel, written);

        assert_eq!(
            stand.press(&mut panel, Key::Enter),
            [super::changed(key, wanted)],
            "{key}"
        );
    }

    let mut panel = stand.panel_at(Section::Text);

    let (x, y) = stand.middle_of_control(&panel, "font.weight");

    panel.pressed(x, y, &around);
    stand.write(&mut panel, "bold");

    assert_eq!(stand.press(&mut panel, Key::Enter), []);
}

#[test]
fn a_number_shown_whole_is_selected_until_it_is_pressed_again() {
    let stand = Stand::new();
    let around = stand.around();
    let mut panel = stand.panel_at(Section::Text);

    let (x, y) = stand.middle_of_control(&panel, "font.weight");

    panel.pressed(x, y, &around);

    let written = panel.typed_in().text.clone();
    let shown = panel.typed_in().selected_text().map(str::to_owned);

    panel.pressed(x, y, &around);

    assert_eq!(shown, Some(written.clone()));
    assert_eq!(panel.typed_in().selected_text(), None);
    assert_eq!(panel.typed_in().text, written);
}

#[test]
fn the_focus_is_shown_to_who_uses_the_keys_and_not_after_a_click() {
    let stand = Stand::new();
    let around = stand.around();
    let wear = Wear::of(&stand.themes[0].1);
    let mut panel = stand.panel_on("cursor.blink");

    let rings = |panel: &Panel| {
        let mut sketch = Sketch::new(&wear, &stand.measure);

        panel.draw(&around, &mut sketch);
        sketch
            .shapes
            .iter()
            .filter(|shape| {
                matches!(shape, Shape::Border { tint, .. } if tint.colour == wear.accent_ink)
                    || matches!(shape, Shape::Moving(crate::Moving::Ring { .. }))
            })
            .count()
    };
    let (x, y) = stand.middle_of_control(&panel, "cursor.blink");

    panel.pressed(x, y, &around);

    assert_eq!(rings(&panel), 0);

    stand.press(&mut panel, Key::Down);

    assert_eq!(rings(&panel), 1);

    let mut panel = stand.panel_at(Section::Window);

    let (x, y) = stand.middle_of_control(&panel, "window.columns");

    panel.pressed(x, y, &around);
    stand.write(&mut panel, "142");
    stand.press(&mut panel, Key::Enter);

    assert_eq!(rings(&panel), 0);
}

#[test]
fn every_setting_has_one_place_and_every_group_one_heading() {
    let stand = Stand::new();
    let around = stand.around();
    let mut keys: Vec<String> = super::fields::all(&around.told)
        .into_iter()
        .map(|field| field.key)
        .collect();

    keys.sort();
    keys.dedup();

    let written = toml::Value::try_from(&stand.config).unwrap();
    let tables = written
        .as_table()
        .unwrap()
        .iter()
        .filter(|(table, _)| !matches!(table.as_str(), "keys" | "version"));

    for (table, value) in tables {
        let is_placed = |wanted: &str| keys.iter().any(|key| key == wanted);
        let within = format!("{table}.");

        assert!(
            is_placed(table) || keys.iter().any(|key| key.starts_with(&within)),
            "[{table}] is nowhere in the settings"
        );

        for key in value.as_table().into_iter().flat_map(|held| held.keys()) {
            let key = format!("{table}.{key}");

            assert!(is_placed(&key), "{key} is nowhere in the settings");
        }
    }

    for section in Section::ALL {
        let panel = stand.panel_at(section);
        let page = panel.page(&panel.fields(&around), &around);
        let headings: Vec<&str> = page
            .headings
            .iter()
            .map(|heading| heading.text.as_str())
            .collect();

        assert_eq!(headings, super::fields::groups_of(section));
        assert_eq!(page.nav.groups.len(), headings.len());
    }
}

#[test]
fn a_group_pressed_at_the_side_is_gone_to_and_the_one_in_view_is_told() {
    let stand = Stand::new();
    let around = stand.around();

    for section in Section::ALL {
        let mut panel = stand.panel_at(section);
        let count = super::fields::groups_of(section).len();

        for group in 0..count {
            let page = panel.page(&panel.fields(&around), &around);
            let (_, rect) = page.nav.groups[group];

            panel.pressed(rect.x + 4.0, rect.y + 4.0, &around);

            let page = panel.page(&panel.fields(&around), &around);
            let heading = page.headings[group].rect;

            assert_eq!(page.active, group);
            assert!(heading.y >= page.view.y - 0.5 && heading.bottom() <= page.view.bottom());
        }

        let view = panel.page(&panel.fields(&around), &around).view;

        panel.scroll(-9000.0, (view.x + 9.0, view.y + 9.0), false, &around);

        assert_eq!(panel.page(&panel.fields(&around), &around).active, 0);
    }
}

#[test]
fn what_is_found_leads_to_its_group_by_the_heading() {
    let stand = Stand::new();
    let around = stand.around();
    let mut panel = stand.panel();

    stand.write(&mut panel, "wheel lines");

    let page = panel.page(&panel.fields(&around), &around);
    let heading = &page.headings[0];

    assert_eq!(heading.text, "Scrolling, wheel");

    panel.pressed(heading.rect.x + 4.0, heading.rect.y + 4.0, &around);

    let page = panel.page(&panel.fields(&around), &around);

    assert_eq!(panel.shown(), super::Shown::Section(Section::Scrolling));
    assert_eq!(page.headings[page.active].text, "Wheel");
}

#[test]
fn only_what_is_changed_is_listed_with_a_way_to_the_file() {
    let mut stand = Stand::new();

    let mut panel = stand.panel();

    stand.press_with(&mut panel, Key::Tab, Modifiers::SHIFT);

    assert_eq!(stand.keys(&panel), [super::fields::FILE]);

    stand.take(&[
        Asked::Change(Change::of("font.size", Said::Fraction(20.0))),
        Asked::Change(Change::of("font.family", Said::Text("Mono One".to_owned()))),
        Asked::Change(Change::of("theme", Said::Text("nord".to_owned()))),
    ]);

    assert_eq!(
        stand.keys(&panel),
        ["theme", "font.family", "font.size", super::fields::FILE]
    );

    let around = stand.around();
    let fields = panel.fields(&around);

    assert!(matches!(&fields[0].control, Control::Themes(names) if names.len() == 1));
    assert!(panel.page(&fields, &around).families.is_none());

    let (x, y) = stand.middle_of_control(&panel, super::fields::FILE);

    assert_eq!(panel.pressed(x, y, &around), [Asked::EditTheFile]);
}

#[test]
fn an_item_of_the_menu_is_left_out_by_a_press_and_a_short_menu_by_one_too() {
    let mut stand = Stand::new();

    let mut panel = stand.panel_on("menu.hides");

    let around = stand.around();
    let fields = panel.fields(&around);

    let page = panel.page(&fields, &around);
    let item = page.items[stand.place(&panel, "menu.hides")];
    let paste = MenuItem::ALL
        .iter()
        .position(|item| *item == MenuItem::Paste)
        .unwrap();

    let row = item.cards.rect(paste);

    let asked = panel.pressed(row.x + 9.0, row.y + 9.0, &around);

    stand.take(&asked);

    assert_eq!(stand.config.menu.hides, [MenuItem::Paste]);

    let asked = panel.pressed(row.x + 9.0, row.y + 9.0, &stand.around());

    stand.take(&asked);

    assert!(stand.config.menu.hides.is_empty());

    let (left, y) = (item.control.right() - 9.0, item.control.y + 9.0);

    let asked = panel.pressed(left, y, &stand.around());

    stand.take(&asked);

    assert_eq!(stand.config.menu.hides, Menu::LEFT_OUT_OF_A_SHORT_ONE);
}

#[test]
fn only_themes_of_the_kind_asked_for_are_shown() {
    let stand = Stand::new();
    let mut panel = stand.panel_on(super::KIND);

    let shown = |panel: &Panel| {
        panel
            .fields(&stand.around())
            .into_iter()
            .find_map(|field| match field.control {
                Control::Themes(names) => Some(names),
                _ => None,
            })
            .unwrap()
    };
    let all = shown(&panel).len();

    assert_eq!(stand.press(&mut panel, Key::Right), []);

    let dark = shown(&panel);

    assert_eq!(stand.press(&mut panel, Key::Right), []);

    let light = shown(&panel);

    assert_eq!(dark.len() + light.len(), all);
    assert!(!dark.is_empty() && dark.iter().all(|theme| !light.contains(theme)));
}

#[test]
fn the_card_chosen_begins_anew_when_the_kind_of_themes_changes() {
    let stand = Stand::new();
    let mut panel = stand.panel_on(super::fields::KIND);

    panel.card = 5;
    stand.press(&mut panel, Key::Right);

    assert_eq!((panel.kind, panel.card), (1, 0));
}

#[test]
fn the_field_that_searches_the_fonts_is_reached_by_the_arrows() {
    let stand = Stand::new();
    let mut panel = stand.panel_at(Section::Text);

    let family = stand.place(&panel, "font.family");

    panel.focused = Some(family - 1);
    stand.press(&mut panel, Key::Down);
    stand.write(&mut panel, "two");

    assert_eq!(
        stand.press(&mut panel, Key::Enter),
        [super::changed(
            "font.family",
            Said::Text("Mono Two".to_owned())
        )]
    );

    stand.press(&mut panel, Key::Up);

    assert_eq!(panel.focused, Some(family - 1));
    assert_eq!(panel.doing, None);
}

#[test]
fn up_from_the_first_font_goes_back_to_the_field_that_searches_them() {
    let stand = Stand::new();
    let mut panel = stand.panel_at(Section::Text);

    panel.focused = Some(stand.place(&panel, "font.family"));
    panel.is_among_the_cards = true;
    stand.press(&mut panel, Key::Up);
    stand.write(&mut panel, "mono");

    assert_eq!(panel.fonts.text, "mono");
    assert!(panel.seek.text.is_empty());
}

#[test]
fn a_list_keeps_its_place_as_the_arrows_go_through_it() {
    let mut stand = Stand::new();

    stand.families = (0..60).map(|nth| format!("Mono {nth}")).collect();

    let mut panel = stand.panel_on("font.bold");
    let scrolled = |panel: &Panel| {
        let around = stand.around();
        let fields = panel.fields(&around);

        let page = panel.page(&fields, &around);

        panel.listed(&fields, &page, &around).unwrap().rows.scrolled
    };

    stand.press(&mut panel, Key::Enter);

    for _ in 0..20 {
        stand.press(&mut panel, Key::Down);
    }

    let at_the_foot = scrolled(&panel);

    for _ in 0..3 {
        stand.press(&mut panel, Key::Up);
    }

    assert!(at_the_foot > 0.0);
    assert_eq!(scrolled(&panel), at_the_foot);

    stand.write(&mut panel, "mono");

    assert_eq!(scrolled(&panel), 0.0);
}

#[test]
fn a_setting_led_to_is_shown_whatever_the_settings_were_left_at() {
    let stand = Stand::new();
    let around = stand.around();
    let mut writing = stand.panel_on("terminal.editor");
    let mut listing = stand.panel_on("font.bold");
    let mut seeking = stand.panel();

    stand.press(&mut writing, Key::Enter);
    stand.press(&mut listing, Key::Enter);
    stand.write(&mut seeking, "blur");

    for mut panel in [writing, listing, seeking] {
        for key in ["window.restore", "theme"] {
            panel.lead_to(key, &around);

            let fields = panel.fields(&around);
            let place = panel.focused.unwrap();
            let page = panel.page(&fields, &around);

            assert_eq!(fields[place].key, key);
            assert_eq!(panel.doing, None);
            assert!(!matches!(fields[place].control, Control::Switch { .. }) || key != "theme");
            assert!(page.items[place].row.y >= page.view.y);
            assert!(page.items[place].row.y < page.view.bottom());
        }
    }
}

#[test]
fn what_the_palette_offers_to_set_is_known_by_its_key() {
    let stand = Stand::new();
    let around = stand.around();
    let mut panel = stand.panel();

    for knob in super::knobs(&around.told) {
        panel.lead_to(&knob.key, &around);

        let fields = panel.fields(&around);

        assert_eq!(fields[panel.focused.unwrap()].key, knob.key);
    }
}

#[test]
fn in_a_window_of_the_least_height_an_open_list_stays_within_it() {
    let mut stand = Stand::new();

    stand.families = (0..60).map(|nth| format!("Mono {nth}")).collect();

    let around = stand.around_in(Rect::new(0.0, 0.0, 320.0, 160.0));
    let body = around.room.body;
    let mut panel = stand.panel_on("font.bold");

    panel.show_the_focused(&around);

    for key in std::iter::once(Key::Enter).chain([Key::Down; 30]) {
        panel.typed(&KeyEvent::pressed(key, Modifiers::NONE), &around);
    }

    let fields = panel.fields(&around);
    let listed = panel
        .listed(&fields, &panel.page(&fields, &around), &around)
        .unwrap();
    let chosen = listed.rows.rows.rect(30);

    assert_eq!(listed.whole.shared_with(&body), listed.whole);
    assert!(listed.rows.within.bottom() <= listed.whole.bottom());
    assert!(chosen.y >= listed.rows.within.y);
    assert!(chosen.bottom() <= listed.rows.within.bottom() + 0.5);
}

#[test]
fn a_number_reaches_all_that_the_settings_file_can_say() {
    let mut stand = Stand::new();

    for (key, written) in [
        ("font.size", "144"),
        ("font.size", "4"),
        ("window.padding", "65535"),
        ("terminal.scrollback-lines", "2500000"),
        ("terminal.notify-after", "86400"),
    ] {
        let mut panel = stand.panel_on(key);

        stand.press(&mut panel, Key::Enter);
        stand.write(&mut panel, written);

        let asked = stand.press(&mut panel, Key::Enter);

        stand.take(&asked);

        let fields = panel.fields(&stand.around());
        let shown = fields[stand.place(&panel, key)].control.written();

        assert_eq!(shown, written, "{key}");
    }
}

#[test]
fn the_bell_is_chosen_beside_the_notices_and_written_as_the_file_says_it() {
    let mut stand = Stand::new();

    let panel = stand.panel_on("terminal.bell");

    let fields = panel.fields(&stand.around());
    let field = &fields[stand.place(&panel, "terminal.bell")];

    let notices = &fields[stand.place(&panel, "terminal.notify-after")];

    assert_eq!(field.control.names(), ["Flash", "Sound", "Both", "None"]);
    assert_eq!(field.group, notices.group);

    let said = field.control.said_by(1).unwrap();

    stand.take(&[Asked::Change(Change::of("terminal.bell", said))]);

    assert_eq!(stand.config.terminal.bell, Bell::Sound);
}

#[test]
fn the_slider_of_the_size_gives_the_sizes_in_use_their_share_of_it() {
    let stand = Stand::new();
    let panel = stand.panel_on("font.size");

    let fields = panel.fields(&stand.around());

    let share = fields[stand.place(&panel, "font.size")].control.share();

    assert!((0.25..0.4).contains(&share), "{share}");
}

#[test]
fn what_is_sent_the_hosts_and_the_labels_are_listed_and_each_can_be_removed() {
    let mut stand = Stand::new();

    stand.config = Settings::parsed(
        "[send]\n\"ctrl+alt+x\" = \"a\\u001b\\r\"\n\n[hosts.\"prod-*\"]\nproduction = true\n\n\
         [labels]\nissue = '#\\d+'\nticket = { pattern = 'T', address = 'https://a/{}' }\n",
    )
    .unwrap()
    .config;

    let panel = stand.panel_at(Section::Shell);
    let told: Vec<(String, String)> = panel
        .fields(&stand.around())
        .into_iter()
        .filter(|field| field.control == Control::Remove)
        .map(|field| (field.label.into_owned(), field.about.into_owned()))
        .collect();

    assert_eq!(
        told,
        [
            ("ctrl+alt+x".to_owned(), "Sends a\\u{1b}\\r".to_owned()),
            (
                "prod-*".to_owned(),
                "colour by its name, production".to_owned()
            ),
            ("issue".to_owned(), "#\\d+".to_owned()),
            ("ticket".to_owned(), "T opens https://a/{}".to_owned()),
        ]
    );
    assert!(
        super::knobs(&stand.around().told)
            .iter()
            .all(|knob| !knob.key.starts_with("send")
                && !knob.key.starts_with("hosts")
                && !knob.key.starts_with("labels"))
    );

    for key in [
        "send.\"ctrl+alt+x\"",
        "hosts.\"prod-*\"",
        "labels.\"issue\"",
        "labels.\"ticket\"",
    ] {
        let mut panel = stand.panel_on(key);

        let asked = stand.press(&mut panel, Key::Enter);

        stand.take(&asked);
    }

    assert_eq!(stand.config, Config::default());
}

#[test]
fn mouse_settings_and_word_breaks_are_shown_written_and_reset_in_the_panel() {
    let mut stand = Stand::new();

    let panel = stand.panel_at(Section::Mouse);
    let mouse_fields = panel.fields(&stand.around());
    let group_of = |key: &str| {
        mouse_fields
            .iter()
            .find(|field| field.key == key)
            .map(|field| field.group)
    };

    assert_eq!(group_of("terminal.word-breaks"), Some("Selecting"));
    assert_eq!(group_of("terminal.middle-click-pastes"), Some("Pasting"));
    assert_eq!(group_of("terminal.focus-follows-mouse"), Some("Focus"));

    let mut panel = stand.panel_on("terminal.focus-follows-mouse");

    let asked = stand.press(&mut panel, Key::Enter);

    stand.take(&asked);

    assert!(stand.config.terminal.focus_follows_mouse);

    let mut panel = stand.panel_on("terminal.middle-click-pastes");

    let asked = stand.press(&mut panel, Key::Enter);

    stand.take(&asked);

    assert!(!stand.config.terminal.middle_click_pastes);

    let mut panel = stand.panel_on("terminal.word-breaks");

    assert_eq!(stand.press(&mut panel, Key::Enter), []);
    assert_eq!(
        stand.press_with(&mut panel, Key::Letter('a'), Modifiers::CONTROL),
        []
    );

    stand.write(&mut panel, "-/");

    let asked = stand.press(&mut panel, Key::Enter);

    stand.take(&asked);

    assert_eq!(stand.config.terminal.word_breaks, "-/");

    let mut panel = stand.panel_on("terminal.word-breaks");

    assert_eq!(stand.press(&mut panel, Key::Enter), []);
    assert_eq!(
        stand.press_with(&mut panel, Key::Letter('a'), Modifiers::CONTROL),
        []
    );
    assert_eq!(stand.press(&mut panel, Key::Backspace), []);

    let asked = stand.press(&mut panel, Key::Enter);

    stand.take(&asked);

    assert_eq!(stand.config.terminal.word_breaks, "");

    let mut panel = stand.panel_on("terminal.word-breaks");

    let asked = stand.press(&mut panel, Key::Delete);

    stand.take(&asked);

    assert_eq!(
        stand.config.terminal.word_breaks,
        Config::default().terminal.word_breaks
    );
}

#[test]
fn what_the_command_line_holds_says_so_and_the_rest_does_not() {
    let stand = Stand::new();
    let held = ["theme.dark", "window.padding", "keys.copy"].map(str::to_owned);

    let mut around = stand.around();

    around.told.held = &held;

    let mut said: Vec<String> = super::fields::all(&around.told)
        .into_iter()
        .filter(|field| {
            field
                .needs
                .is_some_and(|needs| needs.contains("command line"))
        })
        .map(|field| field.key)
        .collect();
    let keys = super::fields::of(Section::Keys, &around.told);
    let of_keys = keys
        .iter()
        .filter(|field| field.needs.is_some())
        .map(|field| field.key.as_str())
        .collect::<Vec<_>>();

    said.sort();

    assert_eq!(said, ["keys.copy", "theme", "theme", "window.padding"]);
    assert_eq!(of_keys, ["keys.copy"]);
}
