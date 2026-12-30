use vibeterm_config::MenuItem;

use super::{
    Around, Section, Shown,
    fields::{Control, FILE, Field, groups_of},
};
use crate::{Measure, Rect, Size, keycaps::width_of_chords};

pub const PRESS_THE_KEYS: &str = "Press the keys";

const NAV: f32 = 204.0;
const NARROW_NAV: f32 = 148.0;
const NARROW: f32 = 760.0;
const ASIDE: f32 = 28.0;
const NARROW_ASIDE: f32 = 18.0;
const WIDEST: f32 = 860.0;
const TITLE: f32 = 32.0;
const SPECIMEN: f32 = 128.0;
const ROW: f32 = 50.0;
const KEY_ROW: f32 = 32.0;
const HEADING: f32 = 34.0;
const BEFORE_A_HEADING: f32 = 8.0;
const CARD: f32 = 92.0;
const LEAST_CARD: f32 = 178.0;
const FAMILY: f32 = 34.0;
const TWO_COLUMNS: f32 = 560.0;
const FAMILIES_BELOW: usize = 8;
const FAMILY_BELOW: &str = "Font family";
const TICKED: f32 = 28.0;
const FROM_THE_TOP: f32 = 48.0;
pub const SEEK: f32 = 34.0;
const STEPS_OF_THE_NAV: [(f32, f32); 3] = [(34.0, 26.0), (30.0, 23.0), (30.0, 0.0)];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Item {
    pub row: Rect,
    pub control: Rect,
    pub undo: Rect,
    pub cards: Cards,
    pub beside: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub text: String,
    pub rect: Rect,
    pub leads_to: Option<(Section, usize)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nav {
    pub whole: Rect,
    pub seek: Rect,
    pub sections: Vec<(Section, Rect)>,
    pub groups: Vec<(&'static str, Rect)>,
    pub changed: Rect,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cards {
    pub at: Rect,
    pub count: usize,
    pub across: usize,
    pub gap: f32,
}

impl Cards {
    pub fn rect(&self, place: usize) -> Rect {
        let column = place % self.across.max(1);
        let row = place / self.across.max(1);

        self.at.moved(
            (self.at.width + self.gap) * column as f32,
            (self.at.height + self.gap) * row as f32,
        )
    }

    pub fn tall(&self) -> f32 {
        let down = self.count.div_ceil(self.across.max(1)) as f32;

        (down * (self.at.height + self.gap) - self.gap).max(0.0)
    }

    pub fn all(self) -> impl Iterator<Item = (usize, Rect)> {
        (0..self.count).map(move |place| (place, self.rect(place)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Families {
    pub place: usize,
    pub within: Rect,
    pub rows: Cards,
    pub scrolled: f32,
    pub most: f32,
}

impl Families {
    pub fn beside(
        place: usize,
        (count, chosen): (usize, usize),
        (within, tall): (Rect, f32),
        scrolled: Option<f32>,
    ) -> Self {
        let most = (tall * count as f32 - within.height).max(0.0);
        let to_the_chosen = tall * chosen as f32 - (within.height - tall) / 2.0;

        let scrolled = scrolled.unwrap_or(to_the_chosen).clamp(0.0, most).round();

        Self {
            place,
            within,
            rows: Cards {
                at: Rect {
                    y: within.y - scrolled,
                    height: tall,
                    ..within
                },
                count,
                across: 1,
                gap: 0.0,
            },
            scrolled,
            most,
        }
    }

    pub fn at(&self, x: f32, y: f32) -> Option<usize> {
        let row = ((y - self.rows.at.y) / self.rows.at.height) as usize;

        (self.within.holds(x, y) && row < self.rows.count).then_some(row)
    }

    pub fn scrolled_to(&self, row: usize) -> f32 {
        let row = self.rows.rect(row);
        let above = self.within.y - row.y;
        let below = row.bottom() - self.within.bottom();

        if above > 0.0 {
            self.scrolled - above
        } else {
            self.scrolled + below.max(0.0)
        }
    }

    pub fn seen(self) -> impl Iterator<Item = (usize, Rect)> {
        self.rows
            .all()
            .filter(move |(_, row)| row.bottom() > self.within.y && row.y < self.within.bottom())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub whole: Rect,
    pub nav: Nav,
    pub view: Rect,
    pub most: f32,
    pub scrolled: f32,
    pub active: usize,
    pub title: Rect,
    pub specimen: Option<Rect>,
    pub headings: Vec<Heading>,
    pub items: Vec<Item>,
    pub families: Option<Families>,
    pub search: Option<Rect>,
    are_families_beside: bool,
}

pub struct Asked<'a> {
    pub fields: &'a [Field],
    pub shown: Shown,
    pub group: Option<usize>,
    pub scrolled: f32,
    pub families_scrolled: Option<f32>,
}

impl Page {
    pub fn of(asked: &Asked<'_>, around: &Around<'_>) -> Self {
        let measure = around.measure;
        let whole = around.room.body;

        let is_narrow = whole.width < measure.of(NARROW);

        let nav = Rect {
            width: measure.of(if is_narrow { NARROW_NAV } else { NAV }),
            ..whole
        };
        let aside = measure.of(if is_narrow { NARROW_ASIDE } else { ASIDE });

        let left = nav.right() + aside;
        let width = (whole.right() - aside - left)
            .min(measure.of(WIDEST))
            .max(measure.of(NARROW_NAV));

        let title = Rect::new(
            left,
            whole.y + measure.of(18.0),
            width,
            measure.of(TITLE).max(measure.large.height),
        );
        let top = title.bottom() + measure.of(10.0);
        let specimen = (asked.shown == Shown::Section(Section::Text))
            .then(|| Rect::new(left, top, width, measure.of(SPECIMEN)));
        let view_top = specimen.map_or(top, |specimen| specimen.bottom() + measure.of(10.0));

        let mut page = Self {
            whole,
            nav: Nav::within(nav, asked.shown, measure),
            title,
            specimen,
            view: Rect::new(
                nav.right(),
                view_top,
                whole.right() - nav.right(),
                (whole.bottom() - view_top).max(0.0),
            ),
            ..Self::default()
        };

        let tall = page.lay_out(asked, (left, width), measure);

        page.scroll_to(asked.scrolled, tall);
        page.active = asked
            .group
            .unwrap_or_else(|| page.group_in_view(asked.shown, measure.of(FROM_THE_TOP)));
        page
    }

    fn group_in_view(&self, shown: Shown, from_the_top: f32) -> usize {
        let last = shown
            .section()
            .map_or(0, |section| groups_of(section).len() - 1);

        if self.most > 0.0 && self.scrolled >= self.most {
            return last;
        }

        self.headings
            .iter()
            .rposition(|heading| heading.rect.y <= self.view.y + from_the_top)
            .unwrap_or(0)
            .min(last)
    }

    fn lay_out(&mut self, asked: &Asked<'_>, (left, width): (f32, f32), measure: &Measure) -> f32 {
        let families = asked
            .fields
            .iter()
            .enumerate()
            .find_map(|(place, field)| Some((place, families_of(field, asked.shown)?)));
        let has_columns = asked.shown.section().is_some()
            && families.is_some()
            && width >= measure.of(TWO_COLUMNS);
        let gap = measure.of(ASIDE);
        let column = ((width - gap) * 0.46).round();

        let (row_left, row_width) = if has_columns {
            (left + column + gap, width - column - gap)
        } else {
            (left, width)
        };
        let mut top = self.view.y;
        let mut heading = String::new();

        for (place, field) in asked.fields.iter().enumerate() {
            if families.is_some_and(|(families, _)| families == place) {
                self.items.push(Item::default());
                continue;
            }

            let named = heading_of(field, asked.shown);

            if named != heading {
                if !heading.is_empty() {
                    top += measure.of(BEFORE_A_HEADING);
                }

                let rect = Rect::new(row_left, top, row_width, measure.of(HEADING));

                self.headings.push(Heading {
                    text: named.clone(),
                    rect,
                    leads_to: led_to(field, asked.shown),
                });
                top = rect.bottom();
                heading = named;
            }

            let item = item_of(field, (row_left, top), row_width, measure);

            top = item.row.bottom();

            if item.cards.count > 0 {
                top += item.cards.tall();
            }

            self.items.push(item);
        }

        let Some((place, listed)) = families else {
            return top - self.view.y + measure.of(20.0);
        };

        let tall = measure.of(FAMILY).max(measure.plain.height);
        let search = Rect::new(
            left,
            self.view.y,
            column,
            measure.of(SEEK).max(measure.plain.height),
        );
        let is_searched = asked.shown.section().is_some();

        let under_the_search = if is_searched {
            search.height + measure.of(8.0)
        } else {
            0.0
        };

        let within = if has_columns {
            self.search = Some(search);

            Rect::new(
                left,
                search.y + under_the_search,
                column,
                (self.view.height - under_the_search - measure.of(16.0)).max(0.0),
            )
        } else {
            let heading = Rect::new(left, top, width, measure.of(HEADING));
            let shown = listed.0.min(FAMILIES_BELOW) as f32;

            let rect = Rect::new(
                left,
                heading.bottom() + under_the_search,
                width,
                tall * shown,
            );

            self.search = is_searched.then_some(Rect {
                y: heading.bottom(),
                width,
                ..search
            });

            self.headings.push(Heading {
                text: FAMILY_BELOW.to_owned(),
                rect: heading,
                leads_to: None,
            });
            top = rect.bottom();
            rect
        };

        self.items[place].row = within;
        self.families = Some(Families::beside(
            place,
            listed,
            (within, tall),
            asked.families_scrolled,
        ));
        self.are_families_beside = has_columns;

        top - self.view.y + measure.of(20.0)
    }

    pub fn cards_of(&self, place: usize) -> Cards {
        self.families
            .filter(|families| families.place == place)
            .map_or(self.items[place].cards, |families| families.rows)
    }

    fn scroll_to(&mut self, scrolled: f32, tall: f32) {
        self.most = (tall - self.view.height).max(0.0);
        self.scrolled = scrolled.clamp(0.0, self.most).round();

        let by = -self.scrolled;

        for heading in &mut self.headings {
            heading.rect = heading.rect.moved(0.0, by);
        }

        for item in &mut self.items {
            item.row = item.row.moved(0.0, by);
            item.control = item.control.moved(0.0, by);
            item.undo = item.undo.moved(0.0, by);
            item.cards.at = item.cards.at.moved(0.0, by);
            item.beside = item.beside.moved(0.0, by);
        }

        if let Some(families) = &mut self.families {
            if self.are_families_beside {
                self.items[families.place].row = families.within;
            } else {
                families.within = families.within.moved(0.0, by);
                families.rows.at = families.rows.at.moved(0.0, by);
                self.search = self.search.map(|search| search.moved(0.0, by));
            }
        }
    }
}

impl Nav {
    fn within(whole: Rect, shown: Shown, measure: &Measure) -> Self {
        let aside = measure.of(12.0);
        let seek = Rect::new(
            whole.x + aside,
            whole.y + measure.of(18.0),
            whole.width - 2.0 * aside,
            measure.of(SEEK).max(measure.plain.height),
        );
        let open = shown.section().map(|section| (section, groups_of(section)));

        let laid = |(row, group): (f32, f32)| {
            Self::laid_out(whole, seek, open.as_ref(), (row, group), measure)
        };
        let fits = |nav: &Self| {
            let last = nav.sections.last().map_or(seek, |(_, last)| *last);
            let last = nav.groups.last().map_or(
                last,
                |(_, group)| {
                    if group.y > last.y { *group } else { last }
                },
            );

            last.bottom() < nav.changed.y
        };

        let [roomy, tight, bare] = STEPS_OF_THE_NAV.map(laid);

        if fits(&roomy) {
            roomy
        } else if fits(&tight) {
            tight
        } else {
            bare
        }
    }

    fn laid_out(
        whole: Rect,
        seek: Rect,
        open: Option<&(Section, Vec<&'static str>)>,
        (row, group): (f32, f32),
        measure: &Measure,
    ) -> Self {
        let row = measure.of(row).max(measure.plain.height);
        let gap = measure.of(2.0);

        let mut nav = Self {
            whole,
            seek,
            ..Self::default()
        };
        let mut top = seek.bottom() + measure.of(14.0);

        for section in Section::ALL {
            let rect = Rect {
                y: top,
                height: row,
                ..seek
            };

            nav.sections.push((section, rect));
            top = rect.bottom() + gap;

            let groups = open
                .filter(|(open, _)| *open == section && group > 0.0)
                .map(|(_, groups)| groups);

            let Some(groups) = groups else {
                continue;
            };

            for name in groups {
                let rect = Rect {
                    y: top,
                    height: measure.of(group).max(measure.small.height),
                    ..seek
                };

                nav.groups.push((*name, rect));
                top = rect.bottom();
            }

            top += gap;
        }

        nav.changed = Rect {
            y: (whole.bottom() - row - measure.of(12.0)).max(top),
            height: row,
            ..seek
        };
        nav
    }
}

fn heading_of(field: &Field, shown: Shown) -> String {
    if shown.section().is_some() || field.key == FILE {
        return field.group.to_owned();
    }

    format!("{}, {}", field.section.name(), field.group.to_lowercase())
}

fn led_to(field: &Field, shown: Shown) -> Option<(Section, usize)> {
    if shown.section().is_some() || field.key == FILE {
        return None;
    }

    let place = groups_of(field.section)
        .iter()
        .position(|group| *group == field.group)?;

    Some((field.section, place))
}

fn families_of(field: &Field, shown: Shown) -> Option<(usize, usize)> {
    match &field.control {
        Control::Pick(families, chosen) if field.is_listed_in(shown) => {
            let chosen = families.iter().position(|family| family == chosen);

            Some((families.len(), chosen.unwrap_or(0)))
        }

        _ => None,
    }
}

fn item_of(field: &Field, (left, top): (f32, f32), width: f32, measure: &Measure) -> Item {
    let is_key = matches!(field.control, Control::Chords(_));

    let tall = if is_key {
        measure.of(KEY_ROW).max(measure.plain.height)
    } else {
        measure
            .of(ROW)
            .max(measure.plain.height + measure.small.height + measure.of(8.0))
    };
    let row = Rect::new(left, top, width, tall);

    if let Control::Themes(names) = &field.control {
        let gap = measure.of(12.0);
        let across = (((width + gap) / (measure.of(LEAST_CARD) + gap)) as usize).max(1);

        let each = ((width + gap) / across as f32 - gap).floor();

        return Item {
            row,
            cards: Cards {
                at: Rect::new(
                    left,
                    row.bottom(),
                    each,
                    measure
                        .of(CARD)
                        .max(measure.code.height * 3.0 + measure.small.height + gap),
                ),
                count: names.len(),
                across,
                gap,
            },
            ..Item::default()
        };
    }

    let control = at_the_right(row, control_size(field, measure), (width * 0.7).floor());
    let side = if field.control == Control::Remove {
        0.0
    } else {
        measure.of(22.0)
    };
    let (cards, beside) = match &field.control {
        Control::Items(items) => items_under(row, items, measure),
        _ => (Cards::default(), Rect::default()),
    };

    Item {
        row,
        control,
        undo: Rect::new(
            control.x - side - measure.of(6.0),
            (row.y + (tall - side) / 2.0).round(),
            side,
            side,
        ),
        cards,
        beside,
    }
}

fn items_under(row: Rect, items: &[(MenuItem, bool)], measure: &Measure) -> (Cards, Rect) {
    let is_wide = row.width >= measure.of(TWO_COLUMNS);
    let gap = measure.of(ASIDE);

    let width = if is_wide {
        ((row.width - gap) * 0.54).round()
    } else {
        row.width
    };
    let cards = Cards {
        at: Rect::new(
            row.x,
            row.bottom(),
            width,
            measure.of(TICKED).max(measure.plain.height),
        ),
        count: items.len(),
        across: 1,
        gap: 0.0,
    };

    let beside = if is_wide {
        Rect::new(
            row.x + width + gap,
            row.bottom(),
            row.width - width - gap,
            cards.tall(),
        )
    } else {
        Rect::default()
    };

    (cards, beside)
}

pub fn control_size(field: &Field, measure: &Measure) -> (f32, f32) {
    let tall = measure.of(26.0).max(measure.plain.height + measure.of(4.0));

    match &field.control {
        Control::Switch { .. } => (measure.of(42.0), measure.of(24.0)),

        control @ (Control::Choice(..) | Control::Items(_)) => {
            let names = control.names();
            let widest = names
                .iter()
                .map(|name| measure.width_in(Size::Small, name))
                .fold(0.0, f32::max);

            (
                (widest + 2.0 * measure.of(9.0)).ceil() * names.len() as f32,
                tall,
            )
        }

        Control::Button(_) | Control::Remove => (
            measure.width_of(&field.control.shown()) + 2.0 * measure.of(16.0),
            tall,
        ),

        Control::Number { is_slid: true, .. } => {
            (measure.of(150.0) + measure.width_of("100.5 pt"), tall)
        }

        Control::Number { .. } => {
            let written = measure.width_of(&format!("{} ", field.control.shown()));
            let shown = measure
                .of(70.0)
                .max(measure.width_of("100 000 "))
                .max(written);

            (2.0 * tall + shown, tall)
        }

        Control::Pick(..) => (measure.of(200.0), tall),
        Control::Text(..) => (measure.of(200.0), tall),

        Control::Chords(chords) => {
            let chords: Vec<String> = chords.iter().map(ToString::to_string).collect();
            let least = measure.width_in(Size::Small, "none");

            let width = width_of_chords(&chords, measure).max(least) + measure.of(8.0);

            (width, measure.of(26.0).max(measure.small.height))
        }

        Control::Themes(_) => (0.0, 0.0),
    }
}

fn at_the_right(row: Rect, size: (f32, f32), room: f32) -> Rect {
    let width = size.0.min(room);

    Rect::new(
        (row.right() - width).round(),
        (row.y + (row.height - size.1) / 2.0).round(),
        width.round(),
        size.1.round(),
    )
}
