use super::{
    Around, Hit, Panel, Section,
    controls::{Style, draw_control, draw_theme, draw_undo},
    fields::{Control, Field},
    page::{Item, Page},
    specimen::{draw_specimen_in, draw_the_cursor},
};
use crate::{
    Along, Coming, Entrance, Glider, Icon, Ink, Lettered, Moving, Rect, Shape, Size, Sketch, Tint,
    mixed, overlay::draw_field, sketch::named,
};

pub struct Face<'a> {
    pub panel: &'a Panel,
    pub fields: &'a [Field],
    pub page: &'a Page,
    pub around: &'a Around<'a>,
    pub style: Style,
}

impl Face<'_> {
    pub fn draw(&self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let page = self.page;

        on.come(Coming {
            fades: false,
            ..Coming::from(Entrance::Settings, (on.of(26.0), 0.0))
        });
        self.draw_the_nav(on);
        on.left(
            page.title,
            self.panel.shown_section().map_or("Found", Section::name),
            Ink::of(wear.text, wear.ground).sized(Size::Large).bold(),
        );
        self.draw_the_specimen(on);

        on.clip_to(Some(page.view));
        self.come_to_the_page(on);
        self.draw_nothing_found(on);

        for (text, rect) in &page.headings {
            if self.is_seen(*rect) {
                on.left(*rect, text, Ink::of(wear.faint, wear.ground).small().bold());
            }
        }

        for (place, field, item) in self.seen() {
            self.draw_a_row(place, field, item, on);
        }

        on.entered();
        self.draw_the_families(on);
        self.draw_scrolled("page", page.view, (page.scrolled, page.most), on);
        on.clip_to(None);
        on.entered();
    }

    fn is_focused(&self, place: usize) -> bool {
        self.panel.focused == Some(place)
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
        let shown = named(self.panel.shown_section());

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
        let page = self.page;
        let radius = on.of(8.0);

        on.fill(
            Rect {
                x: page.nav.right() - on.thin(),
                width: on.thin(),
                ..page.nav
            },
            wear.line,
            0.0,
        );
        self.draw_seek(radius, on);

        for (section, rect) in &page.sections {
            let is_shown = self.panel.shown_section() == Some(*section);
            let is_pointed = self.is_over(Hit::Nav(*section));

            let behind = if is_shown {
                wear.lifted
            } else if is_pointed {
                wear.raised
            } else {
                wear.ground
            };
            let colour = if is_shown || is_pointed {
                wear.text
            } else {
                wear.faint
            };
            let icon = Rect {
                x: rect.x + on.of(10.0),
                width: on.of(16.0),
                ..*rect
            };
            let left = icon.right() + on.of(9.0);

            on.glow(
                ("nav", section),
                *rect,
                wear.raised,
                radius,
                is_pointed && !is_shown,
            );

            if is_shown {
                on.gliding(Glider::Section, Along::Down, *rect, behind, radius);
            }

            on.icon_within(
                icon,
                15.0,
                icon_of(*section),
                if is_shown { wear.accent_ink } else { colour },
                behind,
            );
            on.left(
                Rect {
                    x: left,
                    width: (rect.right() - left).max(0.0),
                    ..*rect
                },
                section.name(),
                Ink::of(colour, behind),
            );
        }
    }

    fn draw_seek(&self, radius: f32, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let seek = self.page.seek;
        let has_the_keys = self.panel.focused.is_none();

        on.fill(seek, wear.raised, radius);

        if has_the_keys {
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

        if self.panel.shown_section() == Some(Section::Cursor) {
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
            on.left(text, field.label, Ink::of(wear.text, wear.ground));
        } else {
            self.two_lines(text, field, on);
        }

        draw_control(
            field,
            item,
            self.panel.doing.as_ref(),
            self.hover(place),
            &self.style,
            on,
        );

        if field.is_said {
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

        on.left(
            Rect {
                y: top,
                height: first,
                ..within
            },
            field.label,
            Ink::of(wear.text, wear.ground),
        );
        on.left(
            Rect {
                y: top + first,
                height: second,
                ..within
            },
            field.about,
            Ink::of(wear.faint, wear.ground).small(),
        );
    }

    fn draw_ring(&self, place: usize, field: &Field, item: &Item, on: &mut Sketch<'_>) {
        if !self.is_focused(place) || item.control.width == 0.0 {
            return;
        }

        let radius = match &field.control {
            Control::Switch { .. } => item.control.height / 2.0,
            _ => self.style.radius,
        };

        on.ring(Glider::Ring, item.control, radius);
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
        let radius = on.of(7.0);
        let outer = on.clip_within(families.within);

        for (row, rect) in families.seen() {
            let name = &names[row];
            let is_chosen = name == chosen;
            let is_pointed = self.is_over(Hit::Family(families.place, row));
            let is_focused = self.is_focused(families.place) && self.panel.card == row;

            let behind = if is_chosen {
                wear.lifted
            } else if is_pointed {
                wear.raised
            } else {
                wear.ground
            };
            let aside = on.of(10.0);
            let check = on.of(14.0);

            if is_chosen {
                on.fill(rect, behind, radius);
                on.icon_within(
                    Rect {
                        x: rect.right() - aside - check,
                        width: check,
                        ..rect
                    },
                    14.0,
                    Icon::Check,
                    wear.accent_ink,
                    behind,
                );
            } else {
                on.glow(("family", name), rect, wear.raised, radius, is_pointed);
            }

            on.shapes.push(Shape::Named {
                rect: Rect {
                    x: rect.x + aside,
                    width: (rect.width - 3.0 * aside - check).max(0.0),
                    ..rect
                },
                family: name.as_str().into(),
                tint: Tint::solid(wear.text),
                behind,
            });

            if is_focused {
                on.border(
                    rect.inset(on.of(1.0)),
                    wear.accent_ink,
                    radius,
                    on.of(2.0).max(1.0),
                );
            }
        }

        self.draw_scrolled(
            "families",
            families.within,
            (families.scrolled, families.most),
            on,
        );
        on.clip_to(outer);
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

    fn draw_scrolled(
        &self,
        who: &str,
        view: Rect,
        (scrolled, most): (f32, f32),
        on: &mut Sketch<'_>,
    ) {
        if most <= 0.0 {
            return;
        }

        let width = on.of(4.0);
        let height = (view.height * view.height / (view.height + most)).max(on.of(24.0));
        let top = view.y + (view.height - height) * scrolled / most;

        on.moving(Moving::Gliding {
            who: Glider::Of(named(("scrolled", who))),
            along: Along::Down,
            rect: Rect::new(
                view.right() - width - on.of(2.0),
                top.round(),
                width,
                height.round(),
            ),
            tint: Tint::solid(mixed(on.wear.ground, on.wear.text, 0.3)),
            radius: width / 2.0,
            is_held: self.panel.is_scrolled_by_hand,
        });
    }
}

const fn icon_of(section: Section) -> Icon {
    match section {
        Section::Appearance => Icon::Look,
        Section::Font => Icon::Font,
        Section::Cursor => Icon::Cursor,
        Section::Window => Icon::Window,
        Section::Terminal => Icon::Terminal,
        Section::Keys => Icon::Keys,
    }
}
