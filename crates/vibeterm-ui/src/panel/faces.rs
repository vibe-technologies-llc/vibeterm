use vibeterm_config::Design;
use vibeterm_core::{Key, Modifiers, Rgb};

use super::{
    Around, Hit, Panel, Section,
    controls::{Style, draw_control, draw_theme, draw_undo, ledger_columns},
    fields::{Control, Field, Kind},
    has_every_section_in_one,
    page::{INSPECTOR_PADDING, Item, Page, TILE_HEAD, is_flat},
    pictures::{
        draw_day_and_night, draw_opacity, draw_spacing, draw_specimen, draw_window, icon_of,
    },
};
use crate::{
    Along, Coming, Entrance, Glider, Icon, Ink, Moving, Rect, Size, Sketch, Tint,
    chrome::{draw_island, leave_island},
    mixed,
    overlay::draw_field,
    sketch::named,
};

const HINTS: [(&str, &str); 5] = [
    ("↑ ↓", "move"),
    ("← →", "change"),
    ("del", "back to default"),
    ("tab", "next section"),
    ("esc", "leave"),
];

pub struct Face<'a> {
    pub panel: &'a Panel,
    pub fields: &'a [Field],
    pub page: &'a Page,
    pub around: &'a Around<'a>,
    pub style: Style,
}

impl Face<'_> {
    pub fn draw(&self, on: &mut Sketch<'_>) {
        match self.style.design {
            Design::Rail => self.draw_in_the_rail(on),
            Design::Hairline => self.draw_the_palette(on),
            Design::Beside => self.draw_beside(on),
            Design::Ledger => self.draw_the_ledger(on),
            Design::Island => self.draw_the_island(on),
        }
    }

    fn is_focused(&self, place: usize) -> bool {
        self.panel.has_the_keys && self.panel.focused == Some(place)
    }

    fn hover(&self, place: usize) -> Option<Hit> {
        self.panel.hover.filter(|hit| hit.place() == Some(place))
    }

    fn is_over(&self, wanted: Hit) -> bool {
        self.panel.hover == Some(wanted)
    }

    fn is_seen(&self, rect: Rect) -> bool {
        let view = self.page.view;
        let beyond = self.reach();

        rect.bottom() > view.y - beyond && rect.y < view.bottom() + beyond
    }

    fn reach(&self) -> f32 {
        self.page.view.height / 2.0
    }

    fn come_to_the_page(&self, on: &mut Sketch<'_>) {
        let shown = (!has_every_section_in_one(self.style.design) && !self.panel.is_seeking())
            .then_some(self.panel.section);

        on.come(Coming {
            reach: self.reach(),
            fades: false,
            is_held: self.panel.is_scrolled_by_hand,
            ..Coming::from(Entrance::Page(named(shown)), (0.0, on.of(8.0)))
                .at((0.0, -self.page.scrolled))
        });
    }

    fn seen(&self) -> impl Iterator<Item = (usize, &Field, &Item)> {
        self.fields
            .iter()
            .zip(&self.page.items)
            .enumerate()
            .map(|(place, (field, item))| (place, field, item))
            .filter(|(.., item)| {
                let cards = Rect {
                    height: item.cards.tall(),
                    ..item.cards.at
                };

                self.is_seen(item.row) || item.cards.count > 0 && self.is_seen(cards)
            })
    }

    fn draw_seek(&self, unless_typed: &str, ground: Rgb, radius: f32, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let seek = self.page.seek;

        if seek.width <= on.of(40.0) {
            return;
        }

        on.fill(seek, ground, radius);

        if self.panel.has_the_keys && self.panel.focused.is_none() {
            on.border(
                seek.inset(-on.of(1.0)),
                wear.accent_ink,
                radius + on.of(1.0),
                on.of(2.0).max(1.0),
            );
        }

        let aside = on.of(10.0);
        let icon = Rect::new(seek.x + aside, seek.y, on.of(14.0), seek.height);
        let left = icon.right() + on.of(8.0);

        on.icon_within(icon, 14.0, Icon::Search, wear.faint, ground);
        self.draw_what_is_sought(
            Rect {
                x: left,
                width: (seek.right() - aside - left).max(0.0),
                ..seek
            },
            unless_typed,
            ground,
            on,
        );
    }

    fn draw_what_is_sought(
        &self,
        within: Rect,
        unless_typed: &str,
        ground: Rgb,
        on: &mut Sketch<'_>,
    ) {
        if let Some(struck) = self.panel.struck {
            let ink = Ink::of(on.wear.text, ground);

            on.left(within, &struck.to_string(), ink);
            return;
        }

        draw_field(
            &self.panel.seek,
            within,
            unless_typed,
            self.panel.has_the_keys && self.panel.doing.is_none(),
            ground,
            on,
        );
    }

    fn draw_controls(&self, place: usize, field: &Field, item: &Item, on: &mut Sketch<'_>) {
        if item.control.width == 0.0 {
            return;
        }

        draw_control(
            field,
            item,
            self.panel.doing.as_ref(),
            self.hover(place),
            &self.style,
            on,
        );

        if field.is_said && item.undo.width > 0.0 {
            draw_undo(
                &field.key,
                item.undo,
                self.style.ground,
                self.is_over(Hit::Undo(place)),
                on,
            );
        }
    }

    fn draw_ring(&self, place: usize, field: &Field, item: &Item, on: &mut Sketch<'_>) {
        if !self.is_focused(place) || item.control.width == 0.0 {
            return;
        }

        let radius = match &field.control {
            Control::Switch { .. } if item.control.height <= on.of(24.0) => {
                item.control.height / 2.0
            }

            _ => self.style.radius,
        };

        let around = if matches!(field.control, Control::Designs(_)) {
            item.control.inset(-on.of(3.0))
        } else {
            item.control
        };

        on.ring(Glider::Ring, around, radius);
    }

    fn draw_cards(&self, place: usize, names: &[usize], item: &Item, on: &mut Sketch<'_>) {
        let told = &self.around.told;

        for (card, rect) in item.cards.all() {
            if !self.is_seen(rect) {
                continue;
            }

            let Some((name, theme)) = names.get(card).and_then(|name| told.themes.get(*name))
            else {
                continue;
            };
            let is_focused = self.is_focused(place) && self.panel.card == card;
            let is_pointed = matches!(
                self.panel.hover,
                Some(Hit::Card(field, over) | Hit::Copy(field, over))
                    if field == place && over == card
            );

            draw_theme(
                (name, theme),
                rect,
                is_focused,
                is_pointed,
                told,
                &self.style,
                on,
            );
        }
    }

    fn draw_headings(&self, ink: Ink, on: &mut Sketch<'_>) {
        for (text, rect) in &self.page.headings {
            if self.is_seen(*rect) {
                on.left(*rect, text, ink);
            }
        }
    }

    fn draw_nothing_found(&self, on: &mut Sketch<'_>) {
        if !self.fields.is_empty() {
            return;
        }

        let view = self.page.view;
        let aside = on.of(28.0).min(view.width / 12.0);
        let sought = match self.panel.struck {
            Some(struck) => format!("Nothing is bound to {struck}."),
            None => format!("No setting has “{}” in it.", self.panel.seek.text.trim()),
        };

        on.left(
            Rect::new(
                view.x + aside,
                view.y + on.of(10.0),
                view.width - 2.0 * aside,
                on.of(30.0),
            ),
            &sought,
            Ink::of(on.wear.faint, self.style.ground),
        );
    }

    fn draw_scrolled(&self, on: &mut Sketch<'_>) {
        let view = self.page.view;

        if self.page.most <= 0.0 {
            return;
        }

        let width = on.of(3.0);
        let height = (view.height * view.height / (view.height + self.page.most)).max(on.of(24.0));
        let top = view.y + (view.height - height) * self.page.scrolled / self.page.most;
        let radius = if self.style.design == Design::Ledger {
            0.0
        } else {
            width / 2.0
        };

        on.moving(Moving::Gliding {
            who: Glider::Of(named("scrolled")),
            along: Along::Down,
            rect: Rect::new(
                view.right() - width - on.of(3.0),
                top.round(),
                width,
                height.round(),
            ),
            tint: Tint::solid(on.wear.faint).faded(0.5),
            radius,
            lifted: None,
            is_held: self.panel.is_scrolled_by_hand,
        });
    }

    fn two_lines(&self, within: Rect, field: &Field, ground: Rgb, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let first = on.measure.plain.height;
        let second = on.measure.small.height;

        let top = (within.y + (within.height - first - second) / 2.0).round();
        let label = Rect {
            y: top,
            height: first,
            ..within
        };

        let taken = on.left(label, field.label, Ink::of(wear.text, ground));

        if self.panel.is_seeking() && self.style.design == Design::Rail {
            let left = label.x + taken + on.of(8.0);

            on.left(
                Rect {
                    x: left,
                    width: (label.right() - left).max(0.0),
                    ..label
                },
                field.section.name(),
                Ink::of(wear.accent_ink, ground).small(),
            );
        }

        on.left(
            Rect {
                y: top + first,
                height: second,
                ..within
            },
            field.about,
            Ink::of(wear.faint, ground).small(),
        );
    }

    fn draw_in_the_rail(&self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let page = self.page;

        on.enter(Entrance::Settings, (0.0, 0.0));
        self.draw_the_nav_of_the_rail(on);
        on.fill(page.whole, wear.ground, 0.0);
        on.clip_to(Some(page.view));
        self.come_to_the_page(on);

        if let Some(specimen) = page.specimen.filter(|rect| self.is_seen(*rect)) {
            let radius = on.of(10.0);
            let ground = self.around.told.theme.background;
            let moves = self.panel.section == Some(Section::Cursor);

            on.fill(specimen, ground, radius);
            on.border(specimen, wear.line, radius, on.thin());
            draw_specimen(specimen.inset(on.of(18.0)), moves, &self.around.told, on);
        }

        self.draw_headings(Ink::of(wear.text, wear.ground).bold(), on);
        self.draw_nothing_found(on);

        for (place, field, item) in self.seen() {
            if let Control::Themes(names) = &field.control {
                if self.panel.section == Some(Section::Appearance) {
                    on.right(
                        item.row,
                        field.about,
                        Ink::of(wear.faint, wear.ground).small(),
                    );
                }

                self.draw_cards(place, names, item, on);
                continue;
            }

            let text = Rect {
                width: (item.control.x - item.row.x - on.of(12.0)).max(0.0),
                ..item.row
            };

            if let Control::Chords(_) = field.control
                && !self.panel.is_seeking()
            {
                on.left(text, field.label, Ink::of(wear.text, wear.ground));
            } else {
                self.two_lines(text, field, wear.ground, on);
                on.fill(
                    Rect {
                        y: item.row.bottom() - on.thin(),
                        height: on.thin(),
                        ..item.row
                    },
                    wear.raised,
                    0.0,
                );
            }

            self.draw_controls(place, field, item, on);
            self.draw_ring(place, field, item, on);
        }

        on.entered();
        self.draw_scrolled(on);
        on.clip_to(None);
        on.entered();
    }

    fn draw_the_nav_of_the_rail(&self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let page = self.page;
        let told = &self.around.told;
        let is_over = self.is_over(Hit::Leave);

        let colour = if is_over { wear.text } else { wear.faint };
        let back = Rect::new(
            page.leave.x + on.of(12.0),
            page.leave.y,
            on.of(16.0),
            page.leave.height,
        );
        let rail = self.around.room.chrome;

        on.icon_within(back, 13.0, Icon::Left, colour, wear.bar);
        on.left(
            Rect {
                x: back.right() + on.of(9.0),
                width: (page.leave.right() - back.right() - on.of(12.0)).max(0.0),
                ..page.leave
            },
            "Back to the tabs",
            Ink::of(colour, wear.bar),
        );
        self.draw_seek("Find a setting", wear.raised, on.of(8.0), on);
        on.clip_to(Some(rail));

        for (section, rect) in &page.nav {
            let Some(section) = section else {
                continue;
            };
            let is_shown = self.panel.section == Some(*section) && !self.panel.is_seeking();
            let is_pointed = self.is_over(Hit::Nav(Some(*section)));
            let radius = on.of(9.0);

            on.glow(
                ("nav", section),
                *rect,
                mixed(wear.bar, wear.text, 0.06),
                radius,
                is_pointed && !is_shown,
            );

            let behind = if is_shown {
                let joined = Rect {
                    x: rect.x - radius,
                    width: rect.width + radius,
                    ..*rect
                };

                on.gliding(Glider::Section, Along::Down, joined, wear.ground, radius);
                wear.ground
            } else if is_pointed {
                mixed(wear.bar, wear.text, 0.06)
            } else {
                wear.bar
            };
            let first = on.of(20.0).max(on.measure.plain.height);
            let second = on.of(18.0).max(on.measure.small.height);

            let top = (rect.y + (rect.height - first - second) / 2.0).round();
            let icon = Rect::new(rect.x + on.of(12.0), top, on.of(16.0), first);
            let left = icon.right() + on.of(9.0);
            let width = (rect.right() - on.of(8.0) - left).max(0.0);

            on.icon_within(
                icon,
                15.0,
                icon_of(*section),
                if is_shown {
                    wear.accent_ink
                } else {
                    wear.faint
                },
                behind,
            );
            on.left(
                Rect::new(left, top, width, first),
                section.name(),
                Ink::of(wear.text, behind).bold_if(is_shown),
            );
            on.left(
                Rect::new(left, top + first, width, second),
                &summary(*section, told),
                Ink::of(wear.faint, behind).small(),
            );
        }

        on.clip_to(None);
    }

    fn draw_beside(&self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let page = self.page;

        on.enter(
            Entrance::Settings,
            (page.whole.width / on.measure.scale, 0.0),
        );
        on.fill(page.whole, wear.bar, 0.0);
        on.fill(
            Rect {
                width: on.thin(),
                ..page.whole
            },
            wear.line,
            0.0,
        );
        self.draw_seek(
            "A setting, or strike some keys",
            wear.raised,
            on.of(8.0),
            on,
        );

        let shown = page.section_seen(self.fields, on.measure);

        for (section, rect) in &page.nav {
            let Some(section) = section else {
                continue;
            };
            let is_shown = shown == Some(*section);
            let is_pointed = self.is_over(Hit::Nav(Some(*section)));
            let behind = if is_shown { wear.lifted } else { wear.bar };

            let colour = if is_shown || is_pointed {
                wear.text
            } else {
                wear.faint
            };
            let icon = Rect {
                y: rect.y + on.of(5.0),
                height: on.of(16.0),
                ..*rect
            };
            let label = Rect {
                y: icon.bottom() + on.of(1.0),
                height: rect.bottom() - icon.bottom() - on.of(5.0),
                ..*rect
            };

            if is_shown {
                on.gliding(
                    Glider::Section,
                    Along::Across,
                    *rect,
                    wear.lifted,
                    on.of(7.0),
                );
            }

            on.icon_within(
                icon,
                15.0,
                icon_of(*section),
                if is_shown { wear.accent_ink } else { colour },
                behind,
            );
            on.middle(label, section.name(), Ink::of(colour, behind).small());
        }

        on.clip_to(Some(page.view));
        self.come_to_the_page(on);
        self.draw_nothing_found(on);

        let over = self
            .panel
            .hover
            .and_then(|hit| hit.place())
            .or(self.panel.focused);

        for (place, field, item) in self.seen() {
            let is_hot = over == Some(place);
            let mut style = self.style;

            let is_lit = is_hot && !matches!(field.control, Control::Themes(_));
            let aside = on.of(8.0);

            if is_lit {
                style.ground = mixed(wear.bar, wear.text, 0.05);
            }

            on.glow(
                ("row", &field.key),
                Rect {
                    x: item.row.x - aside,
                    width: item.row.width + 2.0 * aside,
                    ..item.row
                },
                style.ground,
                0.0,
                is_lit,
            );

            let line = Rect {
                height: item.row.height.min(on.of(38.0)),
                width: if item.control.y > item.row.y + on.of(30.0) || item.control.width == 0.0 {
                    item.row.width
                } else {
                    (item.control.x - item.row.x - on.of(6.0)).max(0.0)
                },
                ..item.row
            };
            let is_key = matches!(field.control, Control::Chords(_));
            let ink = Ink::of(wear.text, style.ground);

            on.left(line, field.label, if is_key { ink.small() } else { ink });

            if let Control::Themes(names) = &field.control {
                on.right(
                    item.row,
                    "Point at one to try it on",
                    Ink::of(wear.faint, wear.bar).small(),
                );
                self.draw_cards(place, names, item, on);
                continue;
            }

            Face { style, ..*self }.draw_controls(place, field, item, on);
            self.draw_ring(place, field, item, on);
        }

        self.draw_headings(Ink::of(wear.text, wear.bar).bold(), on);
        on.entered();
        self.draw_scrolled(on);
        on.clip_to(None);
        self.draw_about(over, on);
        on.entered();
    }

    fn draw_about(&self, over: Option<usize>, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let footer = self.page.footer;
        let aside = on.of(20.0);
        let line = on.of(18.0).max(on.measure.small.height);

        let top = (footer.y + (footer.height - 2.0 * line) / 2.0).round();

        let (first, second) = match over.and_then(|place| self.fields.get(place)) {
            Some(field) => (
                field.about.to_owned(),
                format!("Default: {}", field.unless_said),
            ),
            None => (
                "What you change shows beside you at once.".to_owned(),
                "Esc leaves; nothing needs saving.".to_owned(),
            ),
        };

        on.fill(footer, wear.bar, 0.0);
        on.fill(
            Rect {
                height: on.thin(),
                ..footer
            },
            wear.lifted,
            0.0,
        );

        for (y, text, colour) in [(top, first, wear.text), (top + line, second, wear.faint)] {
            on.left(
                Rect::new(footer.x + aside, y, footer.width - 2.0 * aside, line),
                &text,
                Ink::of(colour, wear.bar).small(),
            );
        }
    }

    fn draw_the_palette(&self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let page = self.page;
        let at = self.panel.at();

        on.enter(Entrance::Settings, (0.0, -6.0));
        on.card(page.whole, wear.bar, on.of(12.0));
        on.icon_within(
            Rect::new(
                page.whole.x + on.of(16.0),
                page.seek.y,
                on.of(16.0),
                page.seek.height,
            ),
            15.0,
            Icon::Settings,
            wear.accent_ink,
            wear.bar,
        );
        self.draw_what_is_sought(page.seek, "Type what you want to change", wear.bar, on);
        self.draw_leave(wear.bar, on);

        for (section, rect) in &page.nav {
            let is_shown = self.panel.section == *section;
            let name = section.map_or("All", Section::name);
            let behind = if is_shown { wear.lifted } else { wear.bar };
            let colour = if is_shown || self.is_over(Hit::Nav(*section)) {
                wear.text
            } else {
                wear.faint
            };

            if is_shown {
                on.gliding(
                    Glider::Section,
                    Along::Across,
                    *rect,
                    wear.lifted,
                    on.of(6.0),
                );
            }

            on.middle(*rect, name, Ink::of(colour, behind));
        }

        for y in [page.view.y, page.footer.y] {
            on.fill(
                Rect::new(page.whole.x, y - on.thin(), page.whole.width, on.thin()),
                wear.lifted,
                0.0,
            );
        }

        on.clip_to(Some(page.view));
        self.come_to_the_page(on);
        self.draw_nothing_found(on);
        self.draw_the_chosen_row(on.of(7.0), on);

        for (text, rect) in &page.headings {
            if self.is_seen(*rect) {
                let below = Rect {
                    x: rect.x + on.of(10.0),
                    y: rect.y + on.of(7.0),
                    height: rect.height - on.of(7.0),
                    ..*rect
                };

                on.left(below, text, Ink::of(wear.faint, wear.bar).small());
            }
        }

        for (place, field, item) in self.seen() {
            if let Control::Themes(names) = &field.control {
                self.draw_cards(place, names, item, on);
                continue;
            }

            let is_chosen = place == at;
            let is_over = self.panel.hover.and_then(|hit| hit.place()) == Some(place);

            let behind = if is_chosen {
                wear.lifted
            } else if is_over {
                wear.raised
            } else {
                wear.bar
            };
            let inner = Rect {
                x: item.row.x + on.of(10.0),
                width: item.row.width - on.of(20.0),
                ..item.row
            };
            let mut style = self.style;

            style.ground = behind;

            on.glow(
                ("row", &field.key),
                item.row,
                behind,
                on.of(7.0),
                is_over && !is_chosen,
            );

            if is_chosen {
                let text = Rect {
                    width: (item.undo.x - inner.x - on.of(8.0)).max(0.0),
                    ..inner
                };

                self.two_lines(text, field, behind, on);
                Face { style, ..*self }.draw_controls(place, field, item, on);
                continue;
            }

            let is_key = matches!(field.control, Control::Chords(_));
            let shown = field.control.shown();
            let width = on.measure.width_of(&shown).min(inner.width / 2.0);

            let room = if is_key {
                item.control.x - inner.x
            } else {
                inner.width - width
            };

            on.left(
                Rect {
                    width: room.max(0.0),
                    ..inner
                },
                field.label,
                Ink::of(wear.text, behind),
            );

            if is_key {
                Face { style, ..*self }.draw_controls(place, field, item, on);
            } else {
                let colour = if field.is_said {
                    wear.accent_ink
                } else {
                    wear.faint
                };

                on.right(inner, &shown, Ink::of(colour, behind));
            }
        }

        on.entered();
        self.draw_scrolled(on);
        on.clip_to(None);

        let mut left = page.footer.x + on.of(16.0);

        for (key, word) in HINTS {
            let width = on.measure.width_in(Size::Small, key)
                + on.of(5.0)
                + on.measure.width_in(Size::Small, word);

            if left + width > page.footer.right() - on.of(10.0) {
                break;
            }

            let at = Rect {
                x: left,
                width: page.footer.right() - left,
                ..page.footer
            };
            let taken = on.left(at, key, Ink::of(wear.text, wear.bar).small()) + on.of(5.0);

            on.left(
                Rect {
                    x: at.x + taken,
                    width: at.width - taken,
                    ..at
                },
                word,
                Ink::of(wear.faint, wear.bar).small(),
            );
            left += width + on.of(18.0);
        }

        on.entered();
    }

    fn draw_the_chosen_row(&self, radius: f32, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let at = self.panel.at();
        let is_of_cards = |field: &Field| matches!(field.control, Control::Themes(_));

        let Some((field, item)) = self.fields.get(at).zip(self.page.items.get(at)) else {
            return;
        };

        if self.style.design == Design::Hairline && is_of_cards(field) {
            return;
        }

        let row = item.row;

        on.gliding(
            Glider::Of(named("chosen row")),
            Along::Down,
            row,
            wear.lifted,
            radius,
        );

        if self.style.design == Design::Ledger {
            let bar = Rect {
                width: on.of(3.0),
                ..row
            };

            on.gliding(
                Glider::Of(named("chosen bar")),
                Along::Down,
                bar,
                wear.accent,
                0.0,
            );
        }
    }

    fn draw_leave(&self, ground: Rgb, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let rect = self.page.leave;
        let is_over = self.is_over(Hit::Leave);

        let behind = if is_over { wear.lifted } else { ground };

        on.glow("leave", rect, behind, on.of(8.0), is_over);
        on.icon_within(rect, 14.0, Icon::Close, wear.text, behind);
    }

    fn draw_the_ledger(&self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let page = self.page;
        let at = self.panel.at();
        let shown = self.fields.get(at).map(|field| field.section);

        on.enter(Entrance::Settings, (0.0, 0.0));
        on.fill(page.whole, wear.ground, 0.0);

        for (section, rect) in &page.nav {
            let Some(section) = section else {
                continue;
            };
            let is_shown = shown == Some(*section);

            let colour = if is_shown || self.is_over(Hit::Nav(Some(*section))) {
                wear.text
            } else {
                wear.faint
            };

            if is_shown {
                on.gliding(
                    Glider::Section,
                    Along::Down,
                    Rect {
                        width: on.of(3.0),
                        ..*rect
                    },
                    wear.accent,
                    0.0,
                );
            }

            on.left(
                Rect {
                    x: rect.x + on.of(14.0),
                    width: rect.width - on.of(14.0),
                    ..*rect
                },
                section.name(),
                Ink::of(colour, wear.ground),
            );
        }

        on.clip_to(Some(page.view));
        self.come_to_the_page(on);
        self.draw_nothing_found(on);

        if !self
            .fields
            .get(at)
            .is_some_and(|field| self.is_on_a_card(field))
        {
            self.draw_the_chosen_row(0.0, on);
        }

        for (text, rect) in &page.headings {
            if self.is_seen(*rect) {
                let inner = Rect {
                    x: rect.x + on.of(14.0),
                    ..*rect
                };

                on.left(inner, text, Ink::of(wear.faint, wear.ground));
            }
        }

        for (place, field, item) in self.seen() {
            if let Control::Themes(names) = &field.control {
                self.draw_cards(place, names, item, on);
            }

            let is_over = matches!(self.panel.hover, Some(Hit::Row(row)) if row == place);

            self.draw_a_line(
                place == at && !self.is_on_a_card(field),
                is_over,
                field,
                item,
                on,
            );
        }

        on.entered();
        self.draw_scrolled(on);
        on.clip_to(None);

        let inspector = page.inspector;
        let edge = if inspector.y > page.whole.y {
            Rect {
                height: on.thin(),
                ..inspector
            }
        } else {
            Rect {
                width: on.thin(),
                ..inspector
            }
        };

        if let Some((_, first)) = page.nav.first() {
            on.fill(
                Rect::new(
                    first.right() - on.thin(),
                    page.whole.y,
                    on.thin(),
                    page.whole.height,
                ),
                wear.lifted,
                0.0,
            );
        }

        on.fill(inspector, wear.bar, 0.0);
        on.fill(edge, wear.lifted, 0.0);

        if let (Some(field), Some(item)) = (self.fields.get(at), page.items.get(at)) {
            self.inspect(at, field, item, on);
        }

        if self.panel.is_seeking() {
            let line = self.around.room.chrome;
            let aside = on.of(9.0);

            let inner = Rect {
                x: line.x + aside,
                width: line.width - 2.0 * aside,
                ..line
            };

            on.fill(line, wear.raised, 0.0);

            let left =
                inner.x + on.left(inner, "/", Ink::of(wear.accent_ink, wear.raised).bold()) + aside;
            let count = format!("{} lines", self.fields.len());
            let told = on.right(inner, &count, Ink::of(wear.faint, wear.raised));

            self.draw_what_is_sought(
                Rect {
                    x: left,
                    width: (inner.right() - told - aside - left).max(0.0),
                    ..inner
                },
                "",
                wear.raised,
                on,
            );
        }

        on.entered();
    }

    fn is_on_a_card(&self, field: &Field) -> bool {
        matches!(field.control, Control::Themes(_)) && self.panel.is_among_the_cards
    }

    fn draw_a_line(
        &self,
        is_chosen: bool,
        is_over: bool,
        field: &Field,
        item: &Item,
        on: &mut Sketch<'_>,
    ) {
        let wear = *on.wear;
        let row = item.row;
        let behind = if is_chosen {
            wear.lifted
        } else if is_over {
            mixed(wear.ground, wear.text, 0.05)
        } else {
            wear.ground
        };

        on.glow(("row", &field.key), row, behind, 0.0, is_over && !is_chosen);

        if field.is_said {
            on.dot(
                Rect::new(row.x + on.of(10.0), row.y, on.of(14.0), row.height),
                6.0,
                wear.accent_ink,
            );
        }

        let (names, values) = ledger_columns(row, on.measure);
        let is_follow = field.key == "theme" && matches!(field.control, Control::Switch { .. });
        let name = if is_follow {
            "theme by the desktop"
        } else {
            &field.key
        };
        let (value, kind) = field.as_written(&self.around.told);
        let colour = match kind {
            Kind::Text => wear.success,
            Kind::Number => wear.info,
            Kind::Truth => wear.accent_ink,
        };

        on.left(names, name, Ink::of(wear.text, behind));

        let taken = on.left(values, &value, Ink::of(colour, behind));

        if let Control::Chords(_) = field.control {
            let left = values.x + taken + on.of(12.0);

            on.left(
                Rect {
                    x: left,
                    width: (values.right() - left).max(0.0),
                    ..values
                },
                field.label,
                Ink::of(wear.faint, behind),
            );
        }
    }

    fn inspect(&self, place: usize, field: &Field, item: &Item, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let told = &self.around.told;
        let inspector = self.page.inspector;
        let inner = inspector.inset(on.of(INSPECTOR_PADDING));
        let line = on.of(20.0).max(on.measure.plain.height);

        let row = |y: f32| Rect {
            y,
            height: line,
            ..inner
        };
        let ink = Ink::of(wear.text, wear.bar);
        let faint = Ink::of(wear.faint, wear.bar);
        let card = match &field.control {
            Control::Themes(names) if self.panel.is_among_the_cards => names
                .get(self.panel.card)
                .and_then(|name| told.themes.get(*name)),
            _ => None,
        };

        on.clip_to(Some(inspector));

        let specimen_tall = (on.measure.terminal.height * 3.0 + on.of(24.0)).min(on.of(170.0));
        let specimen = Rect {
            y: inner.bottom() - specimen_tall,
            height: specimen_tall,
            ..inner
        };
        let is_drawn = matches!(
            field.section,
            Section::Font | Section::Cursor | Section::Appearance
        );

        if let Some((name, theme)) = card {
            on.left(row(inner.y), name, ink.bold());
            on.left(
                row(inner.y + on.of(28.0)),
                "Tried on while you are on this line.",
                faint,
            );
            on.left(
                row(inner.y + on.of(28.0) + line),
                "Enter keeps it; Ctrl+C copies it.",
                faint,
            );

            let each = (inner.width / 8.0).floor();
            let tall = on.of(22.0);
            let top = inner.y + on.of(40.0) + 2.0 * line;

            for (nth, colour) in theme.normal.iter().chain(&theme.bright).enumerate() {
                on.fill(
                    Rect::new(
                        inner.x + each * (nth % 8) as f32,
                        top + tall * (nth / 8) as f32,
                        each,
                        tall,
                    ),
                    *colour,
                    0.0,
                );
            }
        } else {
            on.left(
                Rect {
                    width: inner.width - on.of(30.0),
                    ..row(inner.y)
                },
                field.label,
                ink.bold(),
            );

            on.left(row(inner.y + on.of(28.0)), field.about, faint);

            if let Control::Themes(_) = field.control {
                on.left(
                    row(item.control.y.max(inner.y + on.of(58.0))),
                    told.config.theme.named(told.is_dark),
                    ink,
                );
            } else {
                self.draw_controls(place, field, item, on);
            }

            let first = inner.y + on.of(72.0) + item.control.height.max(on.of(24.0));
            let named = on.measure.plain.width * 9.0 + on.of(12.0);

            for (nth, (name, value)) in (0..).zip([
                ("default", field.unless_said.clone()),
                ("takes", field.takes()),
            ]) {
                let at = row(first + line * nth as f32);

                on.left(at, name, faint);
                on.left(
                    Rect {
                        x: at.x + named,
                        width: (at.width - named).max(0.0),
                        ..at
                    },
                    &value,
                    ink,
                );
            }
        }

        let taken = if card.is_some() { 190.0 } else { 200.0 };

        if is_drawn && specimen.y > inner.y + on.of(taken) {
            on.fill(specimen, told.theme.background, 0.0);
            on.border(specimen, wear.line, 0.0, on.thin());
            draw_specimen(
                specimen.inset(on.of(12.0)),
                field.section == Section::Cursor,
                told,
                on,
            );
        }

        on.clip_to(None);
    }

    fn draw_the_island(&self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let page = self.page;
        let told = &self.around.told;

        draw_island(page.whole, on);
        on.enter(Entrance::Settings, (0.0, 0.0));

        for (section, rect) in &page.nav {
            let Some(section) = section else {
                continue;
            };
            let is_shown = self.panel.section == Some(*section) && !self.panel.is_seeking();
            let behind = if is_shown { wear.ground } else { wear.raised };

            let colour = if is_shown || self.is_over(Hit::Nav(Some(*section))) {
                wear.text
            } else {
                wear.faint
            };

            if is_shown {
                on.gliding(
                    Glider::Section,
                    Along::Across,
                    *rect,
                    wear.ground,
                    rect.height / 2.0,
                );
            }

            on.middle(*rect, section.name(), Ink::of(colour, behind));
        }

        self.draw_seek("Find", wear.ground, page.seek.height / 2.0, on);
        self.draw_leave(wear.raised, on);
        on.clip_to(Some(page.view));
        self.come_to_the_page(on);

        for tile in page.tiles.iter().filter(|tile| self.is_seen(**tile)) {
            on.fill(*tile, wear.ground, on.of(12.0));
        }

        if self.fields.is_empty() {
            self.draw_nothing_found(on);
        }

        if let Some(specimen) = page.specimen {
            let outer = on.clip_within(specimen);

            draw_specimen(
                specimen,
                self.panel.section == Some(Section::Cursor),
                told,
                on,
            );
            on.clip_to(outer);
        }

        if let Some(picture) = page.window_picture {
            draw_window(picture, told, self.style.inset, on);
        }

        if let Some(keyboard) = &page.keyboard {
            let keys = self.keys_pointed_at(self.panel.held);

            keyboard.draw(self.panel.held, &keys, told, self.style.inset, on);
        }

        for (place, field, item) in self.seen() {
            if let Control::Themes(names) = &field.control {
                self.draw_the_head_of_a_tile(item.row, field, on);
                self.draw_cards(place, names, item, on);
                continue;
            }

            if let Control::Chords(_) = field.control {
                self.draw_a_key_in_a_tile(place, field, item, on);
                continue;
            }

            if is_flat(item.row, on.measure) {
                let aside = on.of(14.0);
                let text = Rect {
                    x: item.row.x + aside,
                    width: (item.undo.x - item.row.x - aside).max(0.0),
                    ..item.row
                };

                self.two_lines(text, field, wear.ground, on);
            } else {
                self.draw_the_head_of_a_tile(item.row, field, on);
                self.draw_above_the_control(field, item, on);
            }

            self.draw_controls(place, field, item, on);
            self.draw_ring(place, field, item, on);
        }

        on.entered();
        self.draw_scrolled(on);
        on.clip_to(None);
        on.entered();
        leave_island(on);
    }

    fn keys_pointed_at(&self, held: Modifiers) -> Vec<Key> {
        let over = self
            .panel
            .hover
            .and_then(|hit| hit.place())
            .or(self.panel.focused);

        match over
            .and_then(|place| self.fields.get(place))
            .map(|field| &field.control)
        {
            Some(Control::Chords(chords)) => chords
                .iter()
                .filter(|chord| chord.held == held)
                .map(|chord| chord.key)
                .collect(),
            _ => Vec::new(),
        }
    }

    fn draw_a_key_in_a_tile(&self, place: usize, field: &Field, item: &Item, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let is_over = self.panel.hover.and_then(|hit| hit.place()) == Some(place);

        let behind = if is_over || self.is_focused(place) {
            self.style.inset
        } else {
            wear.ground
        };
        let mut style = self.style;

        style.ground = behind;

        let aside = on.of(14.0);

        on.glow(
            ("row", &field.key),
            Rect {
                x: item.row.x - aside,
                width: item.row.width + aside,
                ..item.row
            },
            behind,
            on.of(7.0),
            behind != wear.ground,
        );

        on.left(
            Rect {
                width: (item.control.x - item.row.x - on.of(8.0)).max(0.0),
                ..item.row
            },
            field.label,
            Ink::of(wear.text, behind),
        );
        Face { style, ..*self }.draw_controls(place, field, item, on);
    }

    fn draw_the_head_of_a_tile(&self, tile: Rect, field: &Field, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let aside = on.of(14.0);
        let head = Rect::new(
            tile.x + aside,
            tile.y + on.of(4.0),
            tile.width - 2.0 * aside - on.of(26.0),
            on.of(TILE_HEAD - 6.0),
        );

        let taken = on.left(head, field.label, Ink::of(wear.text, wear.ground).bold()) + on.of(9.0);

        on.left(
            Rect {
                x: head.x + taken,
                width: (head.width - taken).max(0.0),
                ..head
            },
            field.about,
            Ink::of(wear.faint, wear.ground).small(),
        );
    }

    fn draw_above_the_control(&self, field: &Field, item: &Item, on: &mut Sketch<'_>) {
        let told = &self.around.told;
        let aside = on.of(14.0);
        let top = item.row.y + on.of(TILE_HEAD);

        let above = Rect::new(
            item.row.x + aside,
            top,
            item.row.width - 2.0 * aside,
            (item.control.y - on.of(9.0) - top).max(0.0),
        );

        match (field.key.as_str(), &field.control) {
            ("theme", _) => draw_day_and_night(above, told, on),

            ("window.opacity", Control::Number { value, .. }) => {
                draw_opacity(*value as f32, above, self.style.inset, on);
            }

            (
                key @ ("font.letter-spacing" | "font.line-spacing"),
                Control::Number { value, .. },
            ) => draw_spacing(key, *value, above, on),

            _ => {}
        }
    }
}

fn summary(section: Section, told: &super::Told<'_>) -> String {
    let config = told.config;
    let lower = |control: Control| control.shown();

    match section {
        Section::Appearance => config.theme.named(told.is_dark).to_owned(),

        Section::Font => format!(
            "{} {}",
            config.font.family.as_deref().unwrap_or("The desktop's"),
            config.font.size.points()
        ),

        Section::Window => format!(
            "{} by {}",
            config.window.columns.cells(),
            config.window.lines.cells()
        ),

        Section::Cursor => super::fields::of(Section::Cursor, told)
            .into_iter()
            .filter(|field| matches!(field.control, Control::Choice(..)))
            .map(|field| lower(field.control))
            .collect::<Vec<String>>()
            .join(", "),

        Section::Terminal => super::fields::of(Section::Terminal, told)
            .into_iter()
            .find(|field| field.key == "terminal.scrollback-lines")
            .map(|field| format!("{} lines kept", field.control.shown()))
            .unwrap_or_default(),

        Section::Keys => {
            let own = super::fields::of(Section::Keys, told)
                .iter()
                .filter(|field| field.is_said)
                .count();

            if own == 0 {
                "all default".to_owned()
            } else {
                format!("{own} of your own")
            }
        }
    }
}
