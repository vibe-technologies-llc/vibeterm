use vibeterm_config::MenuItem;

use super::{
    Around, Doing, Hit, Panel, Section, Shown,
    controls::{Style, draw_control, draw_ring, draw_theme, draw_undo},
    fields::{self, Control, Field},
    items::draw_an_item,
    list::{Choices, Sought as Words, draw_choices, draw_search},
    page::{Item, Page},
    specimen::{draw_specimen_in, draw_the_cursor},
};
use crate::{
    Along, Coming, Entrance, Glider, Icon, Ink, Lettered, Rect, Size, Sketch, overlay::draw_field,
    sketch::named,
};

const BEFORE_A_NAME: f32 = 35.0;

pub struct Face<'a> {
    pub panel: &'a Panel,
    pub fields: &'a [Field],
    pub page: &'a Page,
    pub around: &'a Around<'a>,
    pub style: Style,
}

struct Place {
    rect: Rect,
    icon: Icon,
    name: &'static str,
    count: Option<usize>,
    is_shown: bool,
    is_pointed: bool,
}

impl Face<'_> {
    pub fn draw(&self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let page = self.page;

        on.come(Coming {
            fades: false,
            ..Coming::from(Entrance::Settings, (on.of(26.0), 0.0))
        });
        on.clip_to(Some(page.whole));
        self.draw_the_nav(on);
        on.left(
            page.title,
            self.panel.shown().name(),
            Ink::of(wear.text, wear.ground).sized(Size::Large).bold(),
        );
        self.draw_the_specimen(on);

        on.clip_to(Some(page.view));
        self.come_to_the_page(on);
        self.draw_nothing_found(on);

        for (place, heading) in page.headings.iter().enumerate() {
            if self.is_seen(heading.rect) {
                let colour = if self.is_over(Hit::Heading(place)) {
                    wear.text
                } else {
                    wear.faint
                };

                on.left(
                    heading.rect,
                    &heading.text,
                    Ink::of(colour, wear.ground).small().bold(),
                );
            }
        }

        for (place, field, item) in self.seen() {
            self.draw_a_row(place, field, item, on);
        }

        on.entered();
        self.draw_the_families(on);
        on.scrolled(
            "page",
            page.view,
            (page.scrolled, page.most),
            self.panel.is_scrolled_by_hand,
        );
        on.clip_to(None);
        on.entered();
    }

    fn is_focused(&self, place: usize) -> bool {
        self.panel.is_led_by_keys && self.panel.focused == Some(place)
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
        let shown = named(self.panel.shown());

        on.come(Coming {
            reach: self.reach(),
            fades: false,
            is_held: self.panel.is_scrolled_by_hand,
            ..Coming::from(Entrance::Page(shown), (0.0, on.of(14.0))).at((0.0, -self.page.scrolled))
        });
    }

    fn seen(&self) -> impl Iterator<Item = (usize, &Field, &Item)> {
        self.fields
            .iter()
            .zip(&self.page.items)
            .enumerate()
            .map(|(place, (field, item))| (place, field, item))
            .filter(|(place, ..)| {
                self.page
                    .families
                    .is_none_or(|families| families.place != *place)
            })
            .filter(|(.., item)| {
                let cards = Rect {
                    height: item.cards.tall(),
                    ..item.cards.at
                };

                self.is_seen(item.row) || item.cards.count > 0 && self.is_seen(cards)
            })
    }

    fn draw_the_nav(&self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let nav = &self.page.nav;
        let shown = self.panel.shown();
        let is_seeking = shown == Shown::Found;

        on.fill(
            Rect {
                x: nav.whole.right() - on.thin(),
                width: on.thin(),
                ..nav.whole
            },
            wear.line,
            0.0,
        );
        self.draw_seek(on.of(8.0), on);

        for (section, rect) in &nav.sections {
            let found = self
                .fields
                .iter()
                .filter(|field| field.section == *section)
                .count();

            self.draw_a_place(
                &Place {
                    rect: *rect,
                    icon: icon_of(*section),
                    name: section.name(),
                    count: is_seeking.then_some(found),
                    is_shown: shown == Shown::Section(*section),
                    is_pointed: self.is_over(Hit::Nav(*section)),
                },
                on,
            );
        }

        for (place, (name, rect)) in nav.groups.iter().enumerate() {
            let is_shown = self.page.active == place;
            let is_pointed = self.is_over(Hit::Group(place));

            let behind = if is_pointed { wear.raised } else { wear.ground };
            let colour = if is_shown {
                wear.accent_ink
            } else if is_pointed {
                wear.text
            } else {
                wear.faint
            };
            let left = rect.x + on.of(BEFORE_A_NAME);

            on.glow(("group", place), *rect, wear.raised, on.of(6.0), is_pointed);
            on.left(
                Rect {
                    x: left,
                    width: (rect.right() - left).max(0.0),
                    ..*rect
                },
                name,
                Ink::of(colour, behind).small(),
            );
        }

        let changed = nav.changed;

        on.fill(
            Rect {
                y: changed.y - on.of(7.0),
                height: on.thin(),
                ..changed
            },
            wear.line,
            0.0,
        );
        self.draw_a_place(
            &Place {
                rect: changed,
                icon: Icon::Pencil,
                name: Shown::Changed.name(),
                count: Some(fields::changed(&self.around.told).len()),
                is_shown: shown == Shown::Changed,
                is_pointed: self.is_over(Hit::Changed),
            },
            on,
        );
    }

    fn draw_a_place(&self, place: &Place, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let radius = on.of(8.0);
        let rect = place.rect;
        let is_lit = place.is_shown || place.is_pointed;

        let behind = if place.is_shown {
            wear.lifted
        } else if place.is_pointed {
            wear.raised
        } else {
            wear.ground
        };
        let colour = if is_lit { wear.text } else { wear.faint };
        let icon = Rect {
            x: rect.x + on.of(10.0),
            width: on.of(16.0),
            ..rect
        };
        let left = rect.x + on.of(BEFORE_A_NAME);

        on.glow(
            ("nav", place.name),
            rect,
            wear.raised,
            radius,
            place.is_pointed && !place.is_shown,
        );

        if place.is_shown {
            on.gliding(Glider::Section, Along::Down, rect, behind, radius);
        }

        on.icon_within(
            icon,
            15.0,
            place.icon,
            if place.is_shown {
                wear.accent_ink
            } else {
                colour
            },
            behind,
        );

        let within = Rect {
            x: left,
            width: (rect.right() - on.of(10.0) - left).max(0.0),
            ..rect
        };
        let taken = place.count.filter(|count| *count > 0).map_or(0.0, |count| {
            on.right(
                within,
                &count.to_string(),
                Ink::of(wear.accent_ink, behind).small(),
            ) + on.of(6.0)
        });

        on.left(
            Rect {
                width: (within.width - taken).max(0.0),
                ..within
            },
            place.name,
            Ink::of(colour, behind),
        );
    }

    fn draw_seek(&self, radius: f32, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let seek = self.page.nav.seek;
        let has_the_keys = self.panel.focused.is_none();

        let is_sought = has_the_keys && self.panel.is_seeking();
        let edge = if is_sought {
            wear.accent_ink
        } else {
            wear.line
        };

        on.fill(seek, wear.raised, radius);
        on.border(seek, edge, radius, on.thin());

        let aside = on.of(10.0);
        let icon = Rect::new(seek.x + aside, seek.y, on.of(14.0), seek.height);
        let left = icon.right() + on.of(8.0);

        let within = Rect {
            x: left,
            width: (seek.right() - aside - left).max(0.0),
            ..seek
        };

        on.icon_within(icon, 14.0, Icon::Search, wear.faint, wear.raised);

        if let Some(struck) = self.panel.struck {
            on.left(within, &struck.to_string(), Ink::of(wear.text, wear.raised));
            return;
        }

        draw_field(
            &self.panel.seek,
            within,
            "Find a setting",
            has_the_keys && self.panel.doing.is_none(),
            wear.raised,
            on,
        );
    }

    fn is_about_the_cursor(&self) -> bool {
        self.panel.shown().section().is_some_and(|section| {
            fields::groups_of(section).get(self.page.active) == Some(&fields::CURSOR)
        })
    }

    fn draw_the_specimen(&self, on: &mut Sketch<'_>) {
        let Some(rect) = self.page.specimen else {
            return;
        };
        let wear = *on.wear;
        let told = &self.around.told;
        let radius = on.of(10.0);
        let inner = rect.inset(on.of(16.0));

        on.fill(rect, told.theme.background, radius);
        on.border(rect, wear.line, radius, on.thin());

        let outer = on.clip_within(rect.inset(on.of(4.0)));

        if self.is_about_the_cursor() {
            draw_the_cursor(inner, told, on);
        } else {
            let (lettered, is_worn) = self.panel.lettered(self.fields, told);

            draw_specimen_in(inner, lettered.clone(), told, on);
            self.draw_what_the_specimen_is_in(rect, &lettered, is_worn, on);
        }

        on.clip_to(outer);
    }

    fn draw_what_the_specimen_is_in(
        &self,
        rect: Rect,
        lettered: &Lettered,
        is_worn: bool,
        on: &mut Sketch<'_>,
    ) {
        let wear = *on.wear;
        let kept = if is_worn { "" } else { ", not chosen yet" };
        let text = format!("{}, {} pt{kept}", lettered.family, lettered.points);

        let width = on.measure.width_in(Size::Small, &text) + on.of(18.0);
        let tall = on.of(22.0).max(on.measure.small.height);
        let aside = on.of(9.0);

        let tag = Rect::new(
            rect.right() - aside - width,
            rect.bottom() - aside - tall,
            width,
            tall,
        );

        on.fill(tag, wear.lifted, on.of(6.0));
        on.middle(tag, &text, Ink::of(wear.text, wear.lifted).small());
    }

    fn draw_a_row(&self, place: usize, field: &Field, item: &Item, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let row = item.row;

        if let Control::Themes(names) = &field.control {
            self.two_lines(row, field, on);
            self.draw_cards(place, names, item, on);
            return;
        }

        let text = Rect {
            width: (item.undo.x - row.x - on.of(4.0)).max(0.0),
            ..row
        };

        if let Control::Chords(_) = field.control {
            on.left(text, &field.label, Ink::of(wear.text, wear.ground));
        } else {
            self.two_lines(text, field, on);
        }

        if let Control::Items(items) = &field.control {
            self.draw_items(place, field, items, item, on);
        }

        draw_control(
            field,
            item,
            self.panel.doing.as_ref(),
            self.hover(place),
            &self.style,
            on,
        );

        if field.is_said && field.control != Control::Remove {
            draw_undo(
                &field.key,
                item.undo,
                self.style.ground,
                self.is_over(Hit::Undo(place)),
                on,
            );
        }

        self.draw_ring(place, field, item, on);
    }

    fn two_lines(&self, within: Rect, field: &Field, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let first = on.measure.plain.height;
        let second = on.measure.small.height;

        let top = (within.y + (within.height - first - second) / 2.0).round();
        let colour = if field.needs.is_some() {
            wear.faint
        } else {
            wear.text
        };

        on.left(
            Rect {
                y: top,
                height: first,
                ..within
            },
            &field.label,
            Ink::of(colour, wear.ground),
        );
        on.left(
            Rect {
                y: top + first,
                height: second,
                ..within
            },
            field.needs.unwrap_or(&field.about),
            Ink::of(wear.faint, wear.ground).small(),
        );
    }

    fn draw_ring(&self, place: usize, field: &Field, item: &Item, on: &mut Sketch<'_>) {
        let is_under_it =
            self.panel.is_among_the_cards && matches!(field.control, Control::Items(_));

        if !self.is_focused(place) || item.control.width == 0.0 || is_under_it {
            return;
        }

        let radius = match &field.control {
            Control::Switch { .. } => item.control.height / 2.0,
            _ => self.style.radius,
        };

        draw_ring(item.control, radius, on);
    }

    fn draw_items(
        &self,
        place: usize,
        field: &Field,
        items: &[(MenuItem, bool)],
        item: &Item,
        on: &mut Sketch<'_>,
    ) {
        let is_led_here = self.is_focused(place) && self.panel.is_among_the_cards;

        for ((card, row), offered) in item.cards.all().zip(items) {
            if self.is_seen(row) {
                let is_focused = is_led_here && self.panel.card == card;
                let is_pointed = self.is_over(Hit::Card(place, card));

                draw_an_item(*offered, row, (is_focused, is_pointed), on);
            }
        }

        let pointed = match self.panel.hover {
            Some(Hit::Sample(sample)) => Some(sample),
            _ => None,
        };

        if let Some(preview) = self.panel.preview(field, item, self.page, on.measure) {
            preview.draw(self.panel.sample, pointed, on);
        }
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

            draw_theme((name, theme), rect, is_focused, is_pointed, told, on);
        }
    }

    fn draw_the_families(&self, on: &mut Sketch<'_>) {
        let Some(families) = self.page.families else {
            return;
        };
        let Control::Pick(names, chosen) = &self.fields[families.place].control else {
            return;
        };
        let wear = *on.wear;
        let names: Vec<&String> = names.iter().collect();

        let is_led_here = self.is_focused(families.place) || self.panel.doing == Some(Doing::Fonts);
        let pointed = match self.panel.hover {
            Some(Hit::Family(place, row)) if place == families.place => Some(row),
            _ => None,
        };

        if let Some(search) = self.page.search {
            draw_search(
                search,
                &Words {
                    typed: &self.panel.fonts,
                    unless_typed: "Search fonts",
                    count: names.len(),
                    has_the_keys: self.panel.doing == Some(Doing::Fonts),
                },
                wear,
                on,
            );
        }

        draw_choices(
            &families,
            &Choices {
                families: &names,
                chosen,
                at: is_led_here.then_some(self.panel.card),
                pointed,
            },
            wear,
            on,
        );
        on.scrolled(
            "families",
            families.within,
            (families.scrolled, families.most),
            self.panel.is_scrolled_by_hand,
        );
    }

    fn draw_nothing_found(&self, on: &mut Sketch<'_>) {
        if !self.fields.is_empty() {
            return;
        }

        let page = self.page;
        let sought = match self.panel.struck {
            Some(struck) => format!("Nothing is bound to {struck}."),
            None => format!("No setting has “{}” in it.", self.panel.seek.text.trim()),
        };

        on.left(
            Rect {
                y: page.view.y,
                height: on.of(30.0),
                ..page.title
            },
            &sought,
            Ink::of(on.wear.faint, self.style.ground),
        );
    }
}

const fn icon_of(section: Section) -> Icon {
    match section {
        Section::Appearance => Icon::Look,
        Section::Text => Icon::Font,
        Section::Mouse => Icon::Pointer,
        Section::Scrolling => Icon::Scroll,
        Section::Shell => Icon::Terminal,
        Section::Window => Icon::Window,
        Section::Keys => Icon::Keys,
    }
}
