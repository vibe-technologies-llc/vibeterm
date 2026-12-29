use vibeterm_config::{Action, Change, Config, Design, Said, Settings};
use vibeterm_core::{Key, KeyEvent, Modifiers};
use vibeterm_theme::{Catalog, Theme};

use super::{Around, Asked, Hit, Panel, Section, Told, fields::Control};
use crate::{Chrome, ChromeLook, Cover, Measure, Rect, Room, Shape, Sketch, Tabs, Wear, contrast};

const WINDOW: Rect = Rect::new(0.0, 0.0, 1140.0, 680.0);

struct Stand {
    config: Config,
    themes: Vec<(String, Theme)>,
    families: Vec<String>,
    measure: Measure,
}

impl Stand {
    fn new(design: Design) -> Self {
        let catalog = Catalog::shipped();
        let mut config = Config::default();

        config.window.design = design;

        Self {
            config,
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
        let design = self.config.window.design;
        let look = ChromeLook {
            cover: Some(Cover::Settings),
            can_maximize: true,
            can_minimize: true,
            ..ChromeLook::default()
        };
        let tabs = Tabs::with_one("one".to_owned());

        let chrome = Chrome::laid_out(design, &tabs, window, &self.measure, look);

        Around {
            room: Room::within(Some(&chrome), design, window, chrome.body),
            told: Told {
                config: &self.config,
                themes: &self.themes,
                theme: &self.themes[0].1,
                families: &self.families,
                interface_families: &self.families,
                is_dark: true,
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
        Panel::for_a(self.config.window.design)
    }

    fn panel_at(&self, section: Section) -> Panel {
        let mut panel = self.panel();

        panel.go_to(Some(section), &self.around());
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

fn in_every_design(mut done: impl FnMut(Stand)) {
    for design in Design::ALL {
        done(Stand::new(design));
    }
}

#[test]
fn in_every_design_every_control_says_what_the_settings_file_can_hold() {
    in_every_design(|mut stand| {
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
    });
}

#[test]
fn in_every_design_every_setting_is_reached_by_the_keyboard_and_seen_when_it_is() {
    in_every_design(|stand| {
        let around = stand.around();
        let mut reached = std::collections::BTreeSet::new();

        for section in Section::ALL {
            let mut panel = stand.panel_at(section);

            if super::chooses_from_the_start(stand.config.window.design) {
                reached.insert(panel.fields(&around)[panel.at()].key.clone());
            }

            for _ in 0..120 {
                stand.press(&mut panel, Key::Down);

                let fields = panel.fields(&around);
                let Some(place) = panel.focused else {
                    continue;
                };
                let page = panel.page(&fields, &around);

                let item = page.items[place];
                let shown = if panel.is_among_the_cards {
                    item.cards.rect(panel.card)
                } else {
                    item.row
                };

                assert!(
                    shown.y >= page.view.y - 0.5 && shown.bottom() <= page.view.bottom() + 0.5,
                    "{:?} {}: {shown:?} in {:?}",
                    stand.config.window.design,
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
    });
}

#[test]
fn in_every_design_a_setting_is_found_by_a_word_of_it_and_escape_shows_all_again() {
    in_every_design(|stand| {
        let mut panel = stand.panel_at(Section::Font);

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
    });
}

#[test]
fn in_every_design_an_action_is_found_by_striking_its_keys() {
    in_every_design(|stand| {
        let mut panel = stand.panel();
        let held = Modifiers::CONTROL | Modifiers::SHIFT;

        stand.press_with(&mut panel, Key::Letter('f'), held);

        assert_eq!(stand.keys(&panel), ["keys.search"]);

        stand.press(&mut panel, Key::Escape);

        assert!(!panel.is_seeking());
    });
}

#[test]
fn in_every_design_the_design_is_another_by_a_press_and_the_panel_goes_on_from_there() {
    in_every_design(|mut stand| {
        let mut panel = stand.panel_at(Section::Appearance);

        for _ in 0..Design::ALL.len() {
            let before = stand.config.window.design;

            panel.focused = Some(stand.place(&panel, "window.design"));

            let asked = stand.press(&mut panel, Key::Enter);

            stand.take(&asked);

            assert_ne!(stand.config.window.design, before);

            panel.wear_another_design(&stand.around());

            assert_eq!(
                panel.focused,
                Some(stand.place(&panel, "window.design")),
                "{:?}",
                stand.config.window.design
            );
        }
    });
}

#[test]
fn in_every_design_a_click_does_what_it_is_on() {
    in_every_design(|mut stand| {
        let mut panel = stand.panel_at(Section::Cursor);

        panel.focused = Some(stand.place(&panel, "cursor.blink"));

        let (x, y) = stand.middle_of_control(&panel, "cursor.blink");

        let asked = panel.pressed(x, y, &stand.around());

        assert!(!asked.is_empty(), "{:?}", stand.config.window.design);

        stand.take(&asked);

        assert!(stand.config.cursor.blink);

        let around = stand.around();
        let page = panel.page(&panel.fields(&around), &around);

        let Some((_, font)) = page
            .nav
            .iter()
            .find(|(section, _)| *section == Some(Section::Font))
        else {
            panic!("the font is not to be gone to");
        };

        panel.pressed(font.x + 3.0, font.y + 3.0, &around);

        let page = panel.page(&panel.fields(&around), &around);
        let place = stand.place(&panel, "font.family");

        let family = page.items[place].row;

        assert!(
            family.y >= page.view.y && family.bottom() <= page.view.bottom(),
            "{:?}",
            stand.config.window.design
        );
    });
}

#[test]
fn in_every_design_the_opacity_follows_the_pointer_until_it_lets_go() {
    in_every_design(|mut stand| {
        let mut panel = stand.panel_at(Section::Appearance);

        panel.focused = Some(stand.place(&panel, "window.opacity"));

        let around = stand.around();
        let page = panel.page(&panel.fields(&around), &around);
        let control = page.items[stand.place(&panel, "window.opacity")].control;
        let track = super::track_of(control, &stand.measure);
        let y = control.y + control.height / 2.0;

        let asked = panel.pressed(track.x + track.width / 2.0, y, &around);

        assert!(panel.is_sliding());

        stand.take(&asked);

        let half = stand.config.window.opacity.of_one();

        assert!((0.5..=0.6).contains(&half), "{half}");

        let asked = panel.slid(track.x - 400.0, &stand.around());

        stand.take(&asked);

        assert_eq!(stand.config.window.opacity.of_one(), 0.1);

        panel.let_go();

        assert_eq!(panel.slid(track.x, &stand.around()), []);
    });
}

#[test]
fn a_theme_worn_by_day_or_by_night_takes_the_place_of_its_kind() {
    let mut stand = Stand::new(Design::Beside);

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
fn a_theme_pointed_at_is_tried_on_only_where_the_terminal_is_seen() {
    for (design, is_tried) in [
        (Design::Rail, false),
        (Design::Hairline, true),
        (Design::Beside, true),
        (Design::Ledger, true),
        (Design::Island, false),
    ] {
        let stand = Stand::new(design);
        let mut panel = stand.panel_at(Section::Appearance);

        stand.write(&mut panel, "dracula");

        let around = stand.around();
        let page = panel.page(&panel.fields(&around), &around);
        let card = page.items[0].cards.rect(0);

        panel.point(Some((card.x + 5.0, card.y + 5.0)), &around);

        assert_eq!(panel.tries(&around).is_some(), is_tried, "{design:?}");

        panel.point(None, &around);

        assert_eq!(panel.tries(&around), None);
    }
}

#[test]
fn a_theme_the_pointer_rests_on_is_let_go_of_by_the_next_key() {
    let stand = Stand::new(Design::Ledger);
    let mut panel = stand.panel_at(Section::Appearance);

    stand.write(&mut panel, "dracula");

    let around = stand.around();
    let page = panel.page(&panel.fields(&around), &around);
    let card = page.items[0].cards.rect(0);

    panel.point(Some((card.x + 5.0, card.y + 5.0)), &around);

    assert!(panel.tries(&around).is_some());

    stand.press_with(&mut panel, Key::Escape, Modifiers::NONE);
    stand.press_with(&mut panel, Key::Tab, Modifiers::NONE);

    assert_eq!(panel.tries(&around), None);
}

#[test]
fn the_sections_stay_within_the_settings_in_a_narrow_window() {
    in_every_design(|stand| {
        let around = stand.around_in(Rect::new(0.0, 0.0, 420.0, 600.0));
        let panel = stand.panel();

        let page = panel.page(&panel.fields(&around), &around);

        for (section, rect) in &page.nav {
            assert!(
                rect.x >= 0.0 && rect.right() <= page.leave.right().max(page.whole.right()),
                "{:?}: {section:?} at {rect:?}",
                around.design()
            );
        }
    });
}

#[test]
fn a_panel_without_the_keys_shows_no_focus() {
    let stand = Stand::new(Design::Beside);
    let wear = Wear::of(&stand.themes[0].1);
    let mut panel = stand.panel();

    let rings = |panel: &Panel| {
        let mut sketch = Sketch::new(&wear, &stand.measure);

        panel.draw(&stand.around(), &mut sketch);
        sketch
            .shapes
            .iter()
            .filter(|shape| {
                matches!(shape, Shape::Border { tint, .. } if tint.colour == wear.accent_ink)
            })
            .count()
    };
    let with_the_keys = rings(&panel);

    panel.give_the_keys_back();

    assert_eq!(rings(&panel) + 1, with_the_keys);
}

#[test]
fn a_family_is_found_by_typing_and_a_key_is_bound_by_pressing_it() {
    in_every_design(|mut stand| {
        let mut panel = stand.panel_at(Section::Font);

        panel.focused = Some(stand.place(&panel, "font.family"));
        stand.press(&mut panel, Key::Enter);
        stand.write(&mut panel, "two");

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
    });
}

#[test]
fn a_setting_changed_can_be_put_back_as_it_is_made() {
    in_every_design(|mut stand| {
        stand.take(&[Asked::Change(Change::of("font.size", Said::Fraction(20.0)))]);

        let mut panel = stand.panel_at(Section::Font);

        panel.focused = Some(stand.place(&panel, "font.size"));

        let around = stand.around();
        let page = panel.page(&panel.fields(&around), &around);
        let undo = page.items[stand.place(&panel, "font.size")].undo;

        let asked = panel.pressed(undo.x + 5.0, undo.y + 5.0, &around);

        stand.take(&asked);

        assert_eq!(stand.config.font.size, Config::default().font.size);
    });
}

#[test]
fn at_every_size_of_the_window_each_control_is_whole_and_apart_from_the_others() {
    in_every_design(|stand| {
        for (width, height) in [(1140.0, 680.0), (820.0, 520.0), (1900.0, 1000.0)] {
            let around = stand.around_in(Rect::new(0.0, 0.0, width, height));

            for section in Section::ALL {
                let mut panel = stand.panel();

                panel.go_to(Some(section), &around);

                let fields = panel.fields(&around);
                let page = panel.page(&fields, &around);
                let shown: Vec<(usize, Rect)> = page
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(place, item)| {
                        item.control.width > 0.0
                            && (stand.config.window.design != Design::Ledger
                                || *place == panel.at())
                    })
                    .map(|(place, item)| (place, item.control))
                    .collect();

                for (nth, (place, control)) in shown.iter().enumerate() {
                    let whole = if page.inspector.width > 0.0 {
                        page.inspector
                    } else {
                        page.whole
                    };

                    assert!(
                        control.x >= whole.x && control.right() <= whole.right() + 0.5,
                        "{:?} at {width}: {} {control:?} in {whole:?}",
                        stand.config.window.design,
                        fields[*place].key
                    );

                    for (other, another) in &shown[nth + 1..] {
                        let shared = control.shared_with(another);

                        assert!(
                            shared.width * shared.height < 1.0,
                            "{:?} at {width}: {} lies over {}",
                            stand.config.window.design,
                            fields[*place].key,
                            fields[*other].key
                        );
                    }
                }
            }
        }
    });
}

#[test]
fn whatever_is_written_can_be_read_on_what_is_behind_it() {
    const LEAST: f32 = 4.5;

    in_every_design(|stand| {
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

                    assert!(
                        found >= LEAST,
                        "{name}, {:?}, {section:?}: {text} has {found}",
                        stand.config.window.design
                    );
                }
            }
        }
    });
}

#[test]
fn what_is_held_on_the_keyboard_drawn_says_which_keys_are_shown() {
    let stand = Stand::new(Design::Island);
    let mut panel = stand.panel_at(Section::Keys);
    let around = stand.around();

    assert!(stand.keys(&panel).contains(&"keys.copy".to_owned()));
    assert!(!stand.keys(&panel).contains(&"keys.tab-1".to_owned()));

    let page = panel.page(&panel.fields(&around), &around);
    let chips = page.keyboard.unwrap().chips(&around.told, &stand.measure);
    let alt = chips
        .iter()
        .find(|chip| chip.held == Modifiers::ALT)
        .unwrap();

    panel.pressed(alt.rect.x + 3.0, alt.rect.y + 3.0, &around);

    assert!(stand.keys(&panel).contains(&"keys.tab-1".to_owned()));
    assert_eq!(panel.hover, None);
    assert!(panel.point(Some((alt.rect.x + 3.0, alt.rect.y + 3.0)), &around));
    assert_eq!(panel.hover, Some(Hit::Held(Modifiers::ALT)));
}
