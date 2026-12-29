use vibeterm_config::Design;

use super::{
    Around, Section,
    fields::{Control, Field},
    keyboard::{HELD_SHOWN, KEYS_TALL, Keyboard},
};
use crate::{Measure, Rect, Size, chrome::island_of, keycaps::width_of_chords};

pub const RAIL_TOP: f32 = 44.0;
pub const RAIL_ENTRY: f32 = 54.0;
pub const FOOTER: f32 = 58.0;
pub const HINTS: f32 = 37.0;
pub const INSPECTOR_PADDING: f32 = 16.0;
pub const TILE_HEAD: f32 = 34.0;
pub const PRESS_THE_KEYS: &str = "Press the keys";

const SHEET: f32 = 392.0;
const NARROW_SHEET: f32 = 344.0;
const NARROW: f32 = 860.0;
const SECTIONS: f32 = 126.0;
const INSPECTOR: f32 = 336.0;
const INSPECTOR_BELOW: f32 = 172.0;
const ISLAND: f32 = 900.0;
const ISLAND_TALLEST: f32 = 600.0;
const ACROSS: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Item {
    pub row: Rect,
    pub control: Rect,
    pub undo: Rect,
    pub cards: Cards,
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

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub whole: Rect,
    pub areas: Vec<Rect>,
    pub view: Rect,
    pub most: f32,
    pub scrolled: f32,
    pub nav: Vec<(Option<Section>, Rect)>,
    pub seek: Rect,
    pub leave: Rect,
    pub headings: Vec<(String, Rect)>,
    pub specimen: Option<Rect>,
    pub window_picture: Option<Rect>,
    pub tiles: Vec<Rect>,
    pub inspector: Rect,
    pub footer: Rect,
    pub keyboard: Option<Keyboard>,
    pub items: Vec<Item>,
}

pub fn sheet_width(design: Design, body: Rect, measure: &Measure) -> f32 {
    if design != Design::Beside {
        return 0.0;
    }

    let wanted = if body.width < measure.of(NARROW) {
        NARROW_SHEET
    } else {
        SHEET
    };

    measure
        .of(wanted)
        .min((body.width - measure.of(160.0)).max(body.width * 0.6))
        .round()
}

pub struct Asked<'a> {
    pub fields: &'a [Field],
    pub section: Option<Section>,
    pub is_seeking: bool,
    pub scrolled: f32,
    pub focused: usize,
}

impl Page {
    pub fn of(asked: &Asked<'_>, around: &Around<'_>) -> Self {
        match around.room.design {
            Design::Rail => rail(asked, around),
            Design::Hairline => palette(asked, around),
            Design::Beside => beside(asked, around),
            Design::Ledger => ledger(asked, around),
            Design::Island => island(asked, around),
        }
    }

    fn scroll_to(&mut self, scrolled: f32, tall: f32) {
        self.most = (tall - self.view.height).max(0.0);
        self.scrolled = scrolled.clamp(0.0, self.most).round();

        let by = -self.scrolled;

        for rect in self
            .headings
            .iter_mut()
            .map(|(_, rect)| rect)
            .chain(self.specimen.as_mut())
            .chain(self.window_picture.as_mut())
            .chain(&mut self.tiles)
        {
            *rect = rect.moved(0.0, by);
        }

        if let Some(keyboard) = &mut self.keyboard {
            keyboard.at = keyboard.at.moved(0.0, by);
        }

        for item in &mut self.items {
            item.row = item.row.moved(0.0, by);
            item.control = item.control.moved(0.0, by);
            item.undo = item.undo.moved(0.0, by);
            item.cards.at = item.cards.at.moved(0.0, by);
        }
    }

    pub fn section_seen(&self, fields: &[Field], measure: &Measure) -> Option<Section> {
        let line = self.view.y + measure.of(44.0);
        let is_at_the_end = self.most > 0.0 && self.scrolled >= self.most;
        let seen = self.items.iter().position(|item| {
            let end = item.row.bottom().max(item.cards.at.y + item.cards.tall());

            end > line
        });

        if is_at_the_end {
            return fields.last().map(|field| field.section);
        }

        seen.and_then(|place| fields.get(place))
            .map(|field| field.section)
    }
}

pub fn control_size(field: &Field, design: Design, measure: &Measure) -> (f32, f32) {
    let is_slim = design == Design::Beside;
    let tall = measure
        .of(if is_slim { 26.0 } else { 28.0 })
        .max(measure.plain.height + measure.of(4.0));
    let size = if is_slim { Size::Small } else { Size::Plain };

    match &field.control {
        Control::Switch { .. } => {
            let width = if design == Design::Ledger { 44.0 } else { 42.0 };

            (measure.of(width), measure.of(24.0))
        }

        Control::Choice(options, _) => {
            let aside = measure.of(if is_slim { 9.0 } else { 11.0 });
            let widest = options
                .iter()
                .map(|(name, _)| measure.width_in(size, name))
                .fold(0.0, f32::max);

            ((widest + 2.0 * aside).ceil() * options.len() as f32, tall)
        }

        Control::Designs(_) => {
            let each = measure
                .of(56.0)
                .max(measure.width_in(Size::Small, "hairline") + measure.of(4.0));
            let count = Design::ALL.len() as f32;

            (
                (each + measure.of(6.0)) * count - measure.of(6.0),
                measure.of(38.0) + measure.small.height + measure.of(3.0),
            )
        }

        Control::Number { is_slid: true, .. } => {
            let track = if is_slim { 120.0 } else { 150.0 };

            (measure.of(track + 10.0) + measure.width_of("100 %"), tall)
        }

        Control::Number { .. } => {
            let shown = measure.of(if is_slim { 70.0 } else { 82.0 });

            (2.0 * tall + shown.max(measure.width_of("100 000 ")), tall)
        }

        Control::Pick(..) => (measure.of(190.0), tall),
        Control::Text(..) => (measure.of(if is_slim { 170.0 } else { 190.0 }), tall),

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

fn undo_beside(control: Rect, side: f32) -> Rect {
    Rect::new(
        control.x - side - (side / 6.0).round(),
        (control.y + (control.height - side) / 2.0).round(),
        side,
        side,
    )
}

fn count_of(field: &Field) -> usize {
    match &field.control {
        Control::Themes(names) => names.len(),
        _ => 0,
    }
}

fn grid(at: (f32, f32), width: f32, least: f32, tall: f32, gap: f32, count: usize) -> Cards {
    let across = (((width + gap) / (least + gap)) as usize).max(1);
    let each = ((width + gap) / across as f32 - gap).floor();

    Cards {
        at: Rect::new(at.0, at.1, each, tall),
        count,
        across,
        gap,
    }
}

fn rail(asked: &Asked<'_>, around: &Around<'_>) -> Page {
    let measure = around.measure;
    let stage = around.room.body;
    let rail = around.room.chrome;
    let aside = measure.of(28.0);

    let mut nav_top = rail.y + measure.of(RAIL_TOP);

    let leave = Rect::new(rail.x, nav_top, rail.width, measure.of(34.0));

    nav_top = leave.bottom() + measure.of(4.0);

    let seek = Rect::new(
        rail.x + measure.of(8.0),
        nav_top,
        rail.width - measure.of(16.0),
        measure.of(32.0),
    );

    nav_top = seek.bottom() + measure.of(10.0);

    let entry = measure
        .of(RAIL_ENTRY)
        .max(measure.plain.height + measure.small.height + measure.of(8.0));
    let nav: Vec<(Option<Section>, Rect)> = (0..)
        .zip(Section::ALL)
        .map(|(place, section)| {
            let top = nav_top + (entry + measure.of(2.0)) * place as f32;

            (
                Some(section),
                Rect::new(rail.x, top, rail.width - measure.of(8.0), entry),
            )
        })
        .collect();

    let mut page = Page {
        whole: stage,
        areas: vec![
            stage,
            Rect::new(rail.x, leave.y, rail.width, nav_top - leave.y),
        ],
        view: stage,
        nav,
        seek,
        leave,
        ..Page::default()
    };
    let is_keys = !asked.is_seeking && asked.section == Some(Section::Keys);
    let is_drawn =
        !asked.is_seeking && matches!(asked.section, Some(Section::Font | Section::Cursor));
    let width = (stage.width - 2.0 * aside).max(0.0);
    let left = stage.x + aside;
    let mut top = stage.y + measure.of(26.0);

    if is_drawn {
        let height = (measure.terminal.height * 3.0 + measure.of(36.0)).min(measure.of(200.0));

        page.specimen = Some(Rect::new(left, top, width, height));
        top += height + measure.of(14.0);
    }

    if is_keys {
        let tall = keys_in_columns(&mut page, asked.fields, (left, top), width, measure);

        page.scroll_to(asked.scrolled, tall + measure.of(56.0));
        return page;
    }

    for field in asked.fields {
        if count_of(field) > 0 {
            top += measure.of(18.0);

            let heading = Rect::new(left, top, width, measure.of(30.0));

            page.headings.push((field.label.to_owned(), heading));

            let cards = grid(
                (left, heading.bottom()),
                width,
                measure.of(184.0),
                measure.of(92.0).max(measure.small.height * 4.6),
                measure.of(12.0),
                count_of(field),
            );

            top = heading.bottom() + cards.tall();
            page.items.push(Item {
                row: heading,
                cards,
                ..Item::default()
            });
            continue;
        }

        let size = control_size(field, Design::Rail, measure);
        let height = measure
            .of(57.0)
            .max(size.1 + measure.of(16.0))
            .max(measure.plain.height + measure.small.height + measure.of(10.0));
        let row = Rect::new(left, top, width, height);
        let side = measure.of(24.0);

        page.items.push(Item {
            row,
            control: at_the_right(row, size, width * 0.72),
            undo: Rect::new(
                left - side - measure.of(1.0),
                (row.y + (height - side) / 2.0).round(),
                side,
                side,
            ),
            cards: Cards::default(),
        });
        top += height;
    }

    page.scroll_to(asked.scrolled, top - stage.y + measure.of(30.0));
    page
}

fn keys_in_columns(
    page: &mut Page,
    fields: &[Field],
    (left, top): (f32, f32),
    width: f32,
    measure: &Measure,
) -> f32 {
    let gap = measure.of(40.0);
    let row = measure.of(30.0).max(measure.plain.height + measure.of(4.0));
    let heading = measure.of(24.0);
    let after = measure.of(20.0);
    let across: usize = if width > measure.of(620.0) { 2 } else { 1 };

    let each = ((width - gap * (across - 1) as f32) / across as f32).floor();
    let groups: Vec<&[Field]> = fields
        .chunk_by(|one, next| one.group == next.group)
        .collect();
    let tall_of = |group: &[Field]| heading + row * group.len() as f32 + after;

    let whole: f32 = groups.iter().map(|group| tall_of(group)).sum();

    let mut tallest: f32 = 0.0;
    let mut column = 0;
    let mut down = 0.0;

    for group in groups {
        let tall = tall_of(group);

        if across > 1 && column == 0 && down > 0.0 && down + tall / 2.0 > whole / 2.0 {
            column = 1;
            down = 0.0;
        }

        let x = left + (each + gap) * column as f32;
        let mut y = top + down;

        page.headings
            .push((group[0].group.to_owned(), Rect::new(x, y, each, heading)));
        y += heading;

        for field in group {
            page.items.push(key_item(
                Rect::new(x, y, each, row),
                field,
                Design::Rail,
                measure,
            ));
            y += row;
        }

        down += tall;
        tallest = tallest.max(down);
    }

    tallest
}

fn key_item(row: Rect, field: &Field, design: Design, measure: &Measure) -> Item {
    let control = at_the_right(row, control_size(field, design, measure), row.width);
    let side = measure.of(18.0);

    Item {
        row,
        control,
        undo: Rect::new(
            row.x - side - measure.of(2.0),
            (row.y + (row.height - side) / 2.0).round(),
            side,
            side,
        ),
        cards: Cards::default(),
    }
}

fn aside_to_fit<'a>(
    names: impl Iterator<Item = &'a str>,
    room: f32,
    wanted: f32,
    measure: &Measure,
) -> f32 {
    let (count, written) = names.fold((0.0, 0.0), |(count, written), name| {
        (count + 1.0, written + measure.width_of(name))
    });

    ((room - written - measure.of(2.0) * count) / (2.0 * count)).min(wanted)
}

fn beside(asked: &Asked<'_>, around: &Around<'_>) -> Page {
    let measure = around.measure;
    let body = around.room.body;

    let width = sheet_width(Design::Beside, body, measure);
    let whole = Rect {
        x: body.right() - width,
        width,
        ..body
    };
    let aside = measure.of(20.0);

    let left = whole.x + aside;
    let inner = width - 2.0 * aside;

    let seek = Rect::new(left, whole.y + measure.of(12.0), inner, measure.of(32.0));

    let gap = measure.of(2.0);
    let written = |section: Section| measure.width_in(Size::Small, section.name());
    let all_written: f32 = Section::ALL.into_iter().map(written).sum();

    let more = ((inner - 5.0 * gap - all_written) / 6.0).floor();
    let mut at = left;

    let nav: Vec<(Option<Section>, Rect)> = Section::ALL
        .into_iter()
        .map(|section| {
            let width = (written(section) + more).floor();
            let rect = Rect::new(
                at,
                seek.bottom() + measure.of(10.0),
                width,
                measure.of(42.0),
            );

            at += width + gap;
            (Some(section), rect)
        })
        .collect();

    let view_top = nav[0].1.bottom() + measure.of(10.0);
    let footer = Rect::new(
        whole.x,
        whole.bottom() - measure.of(FOOTER),
        width,
        measure.of(FOOTER),
    );

    let mut page = Page {
        whole,
        areas: vec![whole],
        view: Rect::new(whole.x, view_top, width, (footer.y - view_top).max(0.0)),
        nav,
        seek,
        footer,
        ..Page::default()
    };
    let mut top = view_top;
    let mut section = None;

    for field in asked.fields {
        if section != Some(field.section) {
            section = Some(field.section);

            let heading = Rect::new(left, top + measure.of(4.0), inner, measure.of(32.0));

            page.headings
                .push((field.section.name().to_owned(), heading));
            top = heading.bottom();
        }

        if let Control::Chords(_) = field.control {
            let row = Rect::new(left, top, inner, measure.of(30.0));

            page.items
                .push(key_item(row, field, Design::Beside, measure));
            top = row.bottom();
            continue;
        }

        let size = control_size(field, Design::Beside, measure);
        let is_below = size.0 > inner * 0.8;
        let line = measure.of(38.0);

        let row = Rect::new(
            left,
            top,
            inner,
            if is_below {
                line + size.1 + measure.of(6.0)
            } else {
                line
            },
        );
        let side = measure.of(18.0);

        let control = if is_below {
            Rect::new(left, top + line, inner, size.1)
        } else {
            at_the_right(row, size, inner)
        };
        let cards = Cards {
            at: Rect::new(
                left,
                row.bottom() + measure.of(2.0),
                ((inner - measure.of(6.0)) / 2.0).floor(),
                measure.of(38.0),
            ),
            count: count_of(field),
            across: 2,
            gap: measure.of(6.0),
        };

        top = row.bottom();

        if cards.count > 0 {
            top += cards.tall() + measure.of(12.0);
        }

        page.items.push(Item {
            row,
            control,
            undo: Rect::new(
                left - side - measure.of(1.0),
                top.min(row.y) + ((line - side) / 2.0).round(),
                side,
                side,
            ),
            cards,
        });
    }

    page.scroll_to(asked.scrolled, top - view_top + measure.of(20.0));
    page
}

fn palette(asked: &Asked<'_>, around: &Around<'_>) -> Page {
    let measure = around.measure;
    let window = around.room.window;

    let top = measure.of(56.0).min(window.height * 0.1).round();
    let head = measure.of(48.0);
    let chips = measure.of(35.0);
    let hints = measure.of(HINTS);

    let height = (head + chips + measure.of(432.0) + hints)
        .min(window.height - top - measure.of(16.0))
        .round();
    let whole = Rect {
        y: top,
        ..around.room.palette(660.0, height, measure)
    };

    let mut at = whole.x + measure.of(7.0);
    let named = std::iter::once("All").chain(Section::ALL.map(Section::name));

    let aside = aside_to_fit(named, whole.right() - at, measure.of(9.0), measure);

    let nav: Vec<(Option<Section>, Rect)> = std::iter::once(None)
        .chain(Section::ALL.map(Some))
        .map(|section| {
            let name = section.map_or("All", Section::name);
            let width = measure.width_of(name) + 2.0 * aside;
            let rect = Rect::new(at, whole.y + head, width, measure.of(26.0));

            at += width + measure.of(2.0);
            (section, rect)
        })
        .collect();

    let button = measure.of(28.0);
    let leave = Rect::new(
        whole.right() - button - measure.of(10.0),
        whole.y + ((head - button) / 2.0).round(),
        button,
        button,
    );
    let seek = Rect::new(
        whole.x + measure.of(43.0),
        whole.y,
        leave.x - whole.x - measure.of(53.0),
        head,
    );
    let view = Rect::new(
        whole.x + measure.of(6.0),
        whole.y + head + chips,
        whole.width - measure.of(12.0),
        (height - head - chips - hints).max(0.0),
    );

    let mut page = Page {
        whole,
        areas: vec![whole],
        view,
        nav,
        seek,
        leave,
        footer: Rect::new(whole.x, view.bottom(), whole.width, hints),
        ..Page::default()
    };
    let mut top = view.y + measure.of(6.0);
    let mut heading = String::new();

    for (place, field) in asked.fields.iter().enumerate() {
        let name = heading_of(field, asked);
        let count = count_of(field);
        let line = Rect::new(view.x, top, view.width, measure.of(31.0));

        if count == 0 && name != heading {
            if !name.is_empty() {
                page.headings.push((name.clone(), line));
                top = line.bottom();
            }

            heading = name;
        }

        if count > 0 {
            heading = String::new();
            page.headings
                .push(("Themes, worn as you pass them".to_owned(), line));

            let cards = Cards {
                at: Rect::new(view.x, line.bottom(), view.width, measure.of(30.0)),
                count,
                across: 1,
                gap: 0.0,
            };

            top = line.bottom() + cards.tall();
            page.items.push(Item {
                row: line,
                cards,
                ..Item::default()
            });
            continue;
        }

        let is_focused = place == asked.focused;
        let size = control_size(field, Design::Hairline, measure);

        let tall = if is_focused {
            measure.of(54.0).max(size.1 + measure.of(14.0))
        } else {
            measure.of(30.0)
        };
        let row = Rect::new(view.x, top, view.width, tall);
        let inner = Rect {
            width: row.width - measure.of(10.0),
            ..row
        };
        let control = if is_focused || matches!(field.control, Control::Chords(_)) {
            at_the_right(inner, size, inner.width * 0.7)
        } else {
            Rect::default()
        };

        page.items.push(Item {
            row,
            control,
            undo: if is_focused {
                undo_beside(control, measure.of(24.0))
            } else {
                Rect::default()
            },
            cards: Cards::default(),
        });
        top += tall;
    }

    page.scroll_to(asked.scrolled, top - view.y + measure.of(6.0));
    page
}

fn heading_of(field: &Field, asked: &Asked<'_>) -> String {
    let is_alone = asked.section.is_some() && !asked.is_seeking;

    match (field.section, is_alone) {
        (Section::Keys, true) => field.group.to_owned(),
        (_, true) => String::new(),
        (section, false) => section.name().to_owned(),
    }
}

fn ledger(asked: &Asked<'_>, around: &Around<'_>) -> Page {
    let measure = around.measure;
    let whole = around.room.body;

    let is_narrow = whole.width < measure.of(NARROW);

    let sections = if is_narrow { 0.0 } else { measure.of(SECTIONS) };
    let inspector = if is_narrow {
        let height = measure.of(INSPECTOR_BELOW).min(whole.height / 2.0).round();

        Rect::new(whole.x, whole.bottom() - height, whole.width, height)
    } else {
        let width = measure.of(INSPECTOR);

        Rect::new(whole.right() - width, whole.y, width, whole.height)
    };

    let view = Rect::new(
        whole.x + sections,
        whole.y,
        if is_narrow {
            whole.width
        } else {
            inspector.x - whole.x - sections
        },
        if is_narrow {
            inspector.y - whole.y
        } else {
            whole.height
        },
    );
    let nav: Vec<(Option<Section>, Rect)> = (0..)
        .zip(Section::ALL)
        .filter(|_| !is_narrow)
        .map(|(place, section)| {
            let line = measure.of(24.0).max(measure.plain.height);
            let top = whole.y + measure.of(12.0) + line * place as f32;

            (Some(section), Rect::new(whole.x, top, sections, line))
        })
        .collect();

    let mut page = Page {
        whole,
        areas: vec![whole],
        view,
        nav,
        inspector,
        ..Page::default()
    };
    let line = measure.of(22.0).max(measure.plain.height + measure.of(2.0));
    let mut top = view.y + measure.of(12.0);
    let mut section = None;

    let padding = measure.of(INSPECTOR_PADDING);
    let inspected = Rect::new(
        inspector.x + padding,
        inspector.y + measure.of(74.0),
        inspector.width - 2.0 * padding,
        measure.of(30.0),
    );

    for (place, field) in asked.fields.iter().enumerate() {
        if section != Some(field.section) {
            if section.is_some() {
                top += measure.of(12.0);
            }

            section = Some(field.section);

            let heading = Rect::new(view.x, top, view.width, measure.of(24.0));

            page.headings
                .push((field.section.name().to_owned(), heading));
            top = heading.bottom();
        }

        let row = Rect::new(view.x, top, view.width, line);
        let is_focused = place == asked.focused;
        let size = control_size(field, Design::Ledger, measure);
        let control = Rect::new(
            inspected.x,
            inspected.y,
            size.0.min(inspected.width),
            size.1,
        );
        let side = measure.of(24.0);
        let cards = Cards {
            at: Rect::new(view.x, row.bottom(), view.width, line),
            count: count_of(field),
            across: 1,
            gap: 0.0,
        };

        top = row.bottom() + cards.tall();
        page.items.push(Item {
            row,
            control: if is_focused { control } else { Rect::default() },
            undo: if is_focused && field.is_said {
                Rect::new(
                    inspected.right() - side,
                    inspector.y + measure.of(13.0),
                    side,
                    side,
                )
            } else {
                Rect::default()
            },
            cards,
        });
    }

    let focused = page
        .items
        .get(asked.focused)
        .map(|item| (item.control, item.undo));

    page.scroll_to(asked.scrolled, top - view.y + measure.of(12.0));

    if let (Some((control, undo)), Some(item)) = (focused, page.items.get_mut(asked.focused)) {
        item.control = control;
        item.undo = undo;
    }

    page
}

struct Tile {
    key: &'static str,
    span: usize,
    tall: f32,
}

const fn tile(key: &'static str, span: usize, tall: f32) -> Tile {
    Tile { key, span, tall }
}

const SPECIMEN: &str = "specimen";
const WINDOW_PICTURE: &str = "window picture";

fn tiles_of(section: Section) -> Vec<Tile> {
    match section {
        Section::Appearance => vec![
            tile("theme", 6, 146.0),
            tile("window.opacity", 6, 146.0),
            tile("window.design", 12, 122.0),
        ],

        Section::Font => vec![
            tile(SPECIMEN, 8, 100.0),
            tile("font.size", 4, 100.0),
            tile("font.family", 6, 146.0),
            tile("font.interface", 6, 146.0),
            tile("font.hinting", 12, 146.0),
            tile("font.ligatures", 4, 146.0),
            tile("font.letter-spacing", 4, 146.0),
            tile("font.line-spacing", 4, 146.0),
        ],

        Section::Cursor => vec![
            tile(SPECIMEN, 12, 100.0),
            tile("cursor.shape", 6, 126.0),
            tile("cursor.motion", 6, 126.0),
            tile("cursor.blink", 12, 58.0),
        ],

        Section::Window => vec![
            tile(WINDOW_PICTURE, 12, 160.0),
            tile("window.columns", 6, 58.0),
            tile("window.lines", 6, 58.0),
            tile("window.padding", 6, 58.0),
            tile("window.gpu", 6, 58.0),
        ],

        Section::Terminal | Section::Keys => Vec::new(),
    }
}

pub fn is_flat(tile: Rect, measure: &Measure) -> bool {
    tile.height <= measure.of(70.0)
}

fn island(asked: &Asked<'_>, around: &Around<'_>) -> Page {
    let measure = around.measure;
    let window = around.room.window;

    let width = measure
        .of(ISLAND)
        .min(window.width - measure.of(24.0))
        .round();
    let head = measure.of(50.0);
    let aside = measure.of(12.0);
    let gap = measure.of(10.0);
    let mut whole = island_of(width, 0.0, window, measure);

    let button = measure.of(30.0);
    let leave = Rect::new(
        whole.right() - button - measure.of(8.0),
        whole.y + measure.of(10.0),
        button,
        button,
    );
    let mut at = whole.x + aside;

    let pill = aside_to_fit(
        Section::ALL.into_iter().map(Section::name),
        leave.x - gap - at,
        measure.of(if width < measure.of(NARROW) {
            7.0
        } else {
            11.0
        }),
        measure,
    );

    let nav: Vec<(Option<Section>, Rect)> = Section::ALL
        .into_iter()
        .map(|section| {
            let width = measure.width_of(section.name()) + 2.0 * pill;
            let rect = Rect::new(at, leave.y, width, button);

            at += width + measure.of(2.0);
            (Some(section), rect)
        })
        .collect();

    let seek_width = measure.of(170.0).min((leave.x - at - gap).max(0.0));
    let seek = Rect::new(leave.x - gap - seek_width, leave.y, seek_width, button);

    let view = Rect::new(whole.x, whole.y + head, width, 0.0);
    let inner = width - 2.0 * aside;

    let mut flow = Flow {
        left: whole.x + aside,
        top: view.y + measure.of(2.0),
        width: inner,
        gap,
        column: 0,
        tallest: 0.0,
    };
    let mut page = Page {
        nav,
        seek,
        leave,
        items: vec![Item::default(); asked.fields.len()],
        ..Page::default()
    };

    if !asked.is_seeking
        && let Some(section) = asked.section
    {
        for Tile { key, span, tall } in tiles_of(section) {
            let rect = flow.placed(span, measure.of(tall));

            page.tiles.push(rect);

            match key {
                SPECIMEN => page.specimen = Some(rect.inset(measure.of(14.0))),
                WINDOW_PICTURE => page.window_picture = Some(rect.inset(measure.of(12.0))),

                key => {
                    let place = asked.fields.iter().position(|field| {
                        field.key == key && !matches!(field.control, Control::Themes(_))
                    });

                    if let Some(place) = place {
                        page.items[place] = in_a_tile(&asked.fields[place], rect, measure);
                    }
                }
            }
        }
    }

    let is_keys = !asked.is_seeking && asked.section == Some(Section::Keys);

    if is_keys {
        let rect = flow.placed(ACROSS, measure.of(TILE_HEAD) + measure.of(KEYS_TALL));

        page.tiles.push(rect);
        page.keyboard = Some(Keyboard {
            at: rect.inset(aside),
            chips: measure.of(HELD_SHOWN),
        });
    }

    let mut rows: Vec<usize> = Vec::new();

    for (place, field) in asked.fields.iter().enumerate() {
        match &field.control {
            Control::Chords(_) => rows.push(place),

            Control::Themes(names) => {
                let probe = grid(
                    (0.0, 0.0),
                    inner - 2.0 * aside,
                    measure.of(150.0),
                    measure.of(104.0).max(measure.small.height * 5.0),
                    aside,
                    names.len(),
                );
                let tall = measure.of(TILE_HEAD) + probe.tall() + aside;
                let rect = flow.placed(ACROSS, tall);

                page.tiles.push(rect);
                page.items[place] = Item {
                    row: rect,
                    cards: Cards {
                        at: Rect {
                            x: rect.x + aside,
                            y: rect.y + measure.of(TILE_HEAD),
                            ..probe.at
                        },
                        ..probe
                    },
                    ..Item::default()
                };
            }

            _ if page.items[place].row == Rect::default() => {
                let rect = flow.placed(6, measure.of(58.0));

                page.tiles.push(rect);
                page.items[place] = in_a_tile(field, rect, measure);
            }

            _ => {}
        }
    }

    if !rows.is_empty() {
        let across: usize = if inner > measure.of(700.0) { 2 } else { 1 };
        let row = measure.of(30.0);
        let down = rows.len().div_ceil(across);

        let rect = flow.placed(ACROSS, row * down as f32 + 2.0 * aside);
        let between = measure.of(32.0);
        let indent = measure.of(14.0);

        let each =
            ((rect.width - 2.0 * aside - between * (across - 1) as f32) / across as f32).floor();

        page.tiles.push(rect);

        for (nth, place) in rows.into_iter().enumerate() {
            let at = Rect::new(
                rect.x + aside + (each + between) * (nth / down) as f32 + indent,
                rect.y + aside + row * (nth % down) as f32,
                each - indent,
                row,
            );

            page.items[place] = key_item(at, &asked.fields[place], Design::Island, measure);
        }
    }

    let tall = flow.bottom() - view.y;
    let bottom_edge = measure.of(10.0);
    let most = measure
        .of(ISLAND_TALLEST)
        .min(window.height - whole.y - measure.of(16.0));

    whole.height = (head + tall + bottom_edge).min(most).max(head).round();
    page.whole = whole;
    page.areas = vec![whole];
    page.view = Rect {
        height: whole.height - head - bottom_edge,
        ..view
    };
    page.scroll_to(asked.scrolled, tall);
    page
}

struct Flow {
    left: f32,
    top: f32,
    width: f32,
    gap: f32,
    column: usize,
    tallest: f32,
}

impl Flow {
    fn placed(&mut self, span: usize, tall: f32) -> Rect {
        if self.column + span > ACROSS {
            self.top += self.tallest + self.gap;
            self.column = 0;
            self.tallest = 0.0;
        }

        let each = (self.width + self.gap) / ACROSS as f32;
        let left = (self.left + each * self.column as f32).round();
        let right = (self.left + each * (self.column + span) as f32 - self.gap).round();

        self.column += span;
        self.tallest = self.tallest.max(tall);

        Rect::new(left, self.top, right - left, tall)
    }

    fn bottom(&self) -> f32 {
        self.top + self.tallest
    }
}

fn in_a_tile(field: &Field, tile: Rect, measure: &Measure) -> Item {
    let aside = measure.of(14.0);
    let side = measure.of(24.0);
    let size = control_size(field, Design::Island, measure);
    let inner = Rect {
        x: tile.x + aside,
        width: tile.width - 2.0 * aside,
        ..tile
    };

    if is_flat(tile, measure) {
        let control = at_the_right(inner, size, inner.width * 0.6);

        return Item {
            row: tile,
            control,
            undo: undo_beside(control, side),
            cards: Cards::default(),
        };
    }

    let below = Rect {
        y: tile.y + measure.of(TILE_HEAD),
        height: tile.height - measure.of(TILE_HEAD) - measure.of(12.0),
        ..inner
    };
    let at_the_bottom = Rect::new(
        below.x,
        below.bottom() - size.1,
        size.0.min(below.width),
        size.1,
    );

    let control = match &field.control {
        Control::Choice(..) | Control::Designs(_) | Control::Pick(..) => below,
        Control::Switch { .. } if field.key == "font.ligatures" => below,

        Control::Number { .. } if field.key == "font.size" => {
            let tall = measure.of(38.0);

            Rect {
                y: below.y + ((below.height - tall) / 2.0).round(),
                height: tall,
                ..below
            }
        }

        _ => at_the_bottom,
    };

    Item {
        row: tile,
        control,
        undo: Rect::new(
            tile.right() - side - measure.of(9.0),
            tile.y + measure.of(8.0),
            side,
            side,
        ),
        cards: Cards::default(),
    }
}
