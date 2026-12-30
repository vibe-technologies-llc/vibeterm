use vibeterm_config::{MenuItem, When};

use super::{
    controls::draw_ring,
    page::{Item, Page},
};
use crate::{Along, Glider, Icon, Ink, Measure, Rect, Sketch, sketch::named};

const CHIP: f32 = 24.0;
const ROW: f32 = 23.0;
const PARTING: f32 = 7.0;
const AROUND: f32 = 6.0;
const FROM_THE_VIEW: f32 = 12.0;

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum Sample {
    #[default]
    Text,
    Selection,
    Path,
    Host,
    Split,
}

impl Sample {
    pub const ALL: [Self; 5] = [
        Self::Text,
        Self::Selection,
        Self::Path,
        Self::Host,
        Self::Split,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Selection => "Selection",
            Self::Path => "Path",
            Self::Host => "ssh",
            Self::Split => "Split",
        }
    }

    pub const fn showing(when: When) -> Option<Self> {
        match when {
            When::OnAThing | When::OnAPath => Some(Self::Path),
            When::WithASelection => Some(Self::Selection),
            When::OnAHost | When::OnAPathThere => Some(Self::Host),
            When::WhenSplit => Some(Self::Split),
            When::Always | When::WithACommand => None,
        }
    }

    fn holds(self, when: When) -> bool {
        Self::showing(when).is_none_or(|sample| sample == self)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub chips: Vec<(Sample, Rect)>,
    card: Rect,
    rows: Vec<(Option<MenuItem>, Rect)>,
}

impl Preview {
    pub fn beside(
        item: &Item,
        items: &[(MenuItem, bool)],
        sample: Sample,
        page: &Page,
        measure: &Measure,
    ) -> Option<Self> {
        let beside = item.beside;

        if beside.width == 0.0 {
            return None;
        }

        let is_offered = |wanted: &MenuItem| {
            sample.holds(wanted.when())
                && items
                    .iter()
                    .any(|(item, is_shown)| item == wanted && *is_shown)
        };
        let mut shown = Vec::new();

        for group in MenuItem::GROUPS {
            let mut group = group.iter().copied().filter(&is_offered).peekable();

            if group.peek().is_some() && !shown.is_empty() {
                shown.push(None);
            }

            shown.extend(group.map(Some));
        }

        let row = measure.of(ROW).max(measure.small.height);
        let parting = measure.of(PARTING);

        let height_of = |line: &Option<MenuItem>| if line.is_some() { row } else { parting };

        let around = measure.of(AROUND);
        let chip = measure.of(CHIP).max(measure.small.height);
        let under_the_chips = chip + measure.of(10.0);
        let tall = shown.iter().map(height_of).sum::<f32>() + 2.0 * around;

        let top = (page.view.y + measure.of(FROM_THE_VIEW))
            .min(beside.bottom() - under_the_chips - tall)
            .max(beside.y)
            .round();
        let each = beside.width / Sample::ALL.len() as f32;

        let chips = (0..)
            .zip(Sample::ALL)
            .map(|(place, sample)| {
                let left = beside.x + each * place as f32;

                (sample, Rect::new(left, top, each, chip))
            })
            .collect();

        let card = Rect::new(beside.x, top + under_the_chips, beside.width, tall);
        let inner = card.inset(around);

        let mut under = inner.y;

        let rows = shown
            .into_iter()
            .map(|line| {
                let rect = Rect {
                    y: under,
                    height: height_of(&line),
                    ..inner
                };

                under = rect.bottom();
                (line, rect)
            })
            .collect();

        Some(Self { chips, card, rows })
    }

    pub fn draw(&self, sample: Sample, pointed: Option<Sample>, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let radius = on.of(6.0);

        for (chip, rect) in &self.chips {
            let is_shown = *chip == sample;
            let behind = if is_shown { wear.lifted } else { wear.ground };
            let colour = if is_shown || pointed == Some(*chip) {
                wear.text
            } else {
                wear.faint
            };

            if is_shown {
                on.gliding(
                    Glider::Of(named("sample")),
                    Along::Across,
                    *rect,
                    behind,
                    radius,
                );
            }

            on.middle(*rect, chip.name(), Ink::of(colour, behind).small());
        }

        on.fill(self.card, wear.raised, on.of(9.0));
        on.border(self.card, wear.line, on.of(9.0), on.thin());

        for (line, rect) in &self.rows {
            let Some(item) = line else {
                on.fill(
                    rect.centered(rect.width - on.of(12.0), on.thin()),
                    wear.line,
                    0.0,
                );
                continue;
            };
            let icon = Rect {
                x: rect.x + on.of(8.0),
                width: on.of(12.0),
                ..*rect
            };
            let left = icon.right() + on.of(9.0);

            on.icon_within(icon, 12.0, icon_of_an_item(*item), wear.faint, wear.raised);
            on.left(
                Rect {
                    x: left,
                    width: (rect.right() - left).max(0.0),
                    ..*rect
                },
                item.label(),
                Ink::of(wear.text, wear.raised).small(),
            );
        }
    }
}

pub fn draw_an_item(
    (item, is_shown): (MenuItem, bool),
    row: Rect,
    (is_focused, is_pointed): (bool, bool),
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let radius = on.of(6.0);
    let behind = if is_pointed { wear.raised } else { wear.ground };

    on.glow(("item", item), row, behind, radius, is_pointed);

    let side = on.of(16.0);
    let tick = Rect {
        x: row.x + on.of(6.0),
        width: side,
        ..row
    }
    .centered(side, side);

    on.border(tick, wear.faint, on.of(4.0), on.thin());
    on.glow(("tick", item), tick, wear.accent, on.of(4.0), is_shown);

    if is_shown {
        on.icon_within(tick, 11.0, Icon::Check, wear.on_accent, wear.accent);
    }

    let left = tick.right() + on.of(10.0);
    let within = Rect {
        x: left,
        width: (row.right() - on.of(8.0) - left).max(0.0),
        ..row
    };
    let taken = on.right(
        within,
        item.when().told(),
        Ink::of(wear.faint, behind).small(),
    ) + on.of(10.0);
    let colour = if is_shown { wear.text } else { wear.faint };

    on.left(
        Rect {
            width: (within.width - taken).max(0.0),
            ..within
        },
        item.label(),
        Ink::of(colour, behind),
    );

    if is_focused {
        draw_ring(row.inset(on.of(3.0)), on.of(4.0), on);
    }
}

pub const fn icon_of_an_item(item: MenuItem) -> Icon {
    match item {
        MenuItem::OpenIt => Icon::Open,

        MenuItem::CopyIt
        | MenuItem::Copy
        | MenuItem::CopyCommand
        | MenuItem::CopyOutput
        | MenuItem::CopyBoth
        | MenuItem::CopyFolder => Icon::Copy,

        MenuItem::ShowInFolder | MenuItem::OpenFolder => Icon::Folder,
        MenuItem::Download => Icon::Fetch,
        MenuItem::BrowseThere => Icon::Folder,
        MenuItem::LookUp | MenuItem::TabThere | MenuItem::SplitThere => Icon::Globe,
        MenuItem::Paste => Icon::Paste,
        MenuItem::SelectAll | MenuItem::SelectOutput => Icon::Cursor,
        MenuItem::Search => Icon::Search,
        MenuItem::RunAgain => Icon::Restart,
        MenuItem::EditOutput => Icon::Pencil,
        MenuItem::OpenTab => Icon::Plus,
        MenuItem::SplitRight => Icon::SplitRight,
        MenuItem::SplitDown => Icon::SplitDown,
        MenuItem::FillTheTab => Icon::Maximize,
        MenuItem::TypeInAll => Icon::Together,
        MenuItem::PaneToTab => Icon::Terminal,
        MenuItem::ClosePane => Icon::Close,
        MenuItem::ClearScrollback => Icon::Trash,
        MenuItem::Settings => Icon::Settings,
    }
}
