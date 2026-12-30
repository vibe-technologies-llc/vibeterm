mod labels;
mod menu;
mod message;
mod palette;
mod question;
mod rename;
mod search;
mod secret;

use vibeterm_core::Rgb;

pub use self::{
    labels::{Label, Labelled, Labels},
    menu::Menu,
    message::Message,
    palette::{Entry, Palette, Picked},
    question::{Answer, Question},
    rename::{Rename, Renamed},
    search::{Search, Searched},
    secret::Secret,
};
use crate::{Chrome, Glider, Ink, Measure, Part, Rect, Sketch, TabId, TextField, mixed};

const PALETTE_TOP: f32 = 56.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub window: Rect,
    pub body: Rect,
    pub chrome: Rect,
    from: Option<Rect>,
}

impl Room {
    pub fn within(chrome: Option<&Chrome>, window: Rect, body: Rect) -> Self {
        Self {
            window,
            body,
            chrome: chrome.map_or(Rect::default(), |chrome| chrome.whole),
            from: None,
        }
    }

    pub fn hung_from(self, chrome: Option<&Chrome>, tab: Option<TabId>) -> Self {
        let from = chrome.and_then(|chrome| {
            tab.and_then(|tab| chrome.tab_rect(tab))
                .or_else(|| chrome.part_rect(Part::Close))
        });

        Self { from, ..self }
    }

    pub(crate) fn palette(&self, width: f32, height: f32, measure: &Measure) -> Rect {
        let width = measure
            .of(width)
            .min(self.window.width - measure.of(32.0))
            .round();

        Rect::new(
            ((self.window.width - width) / 2.0).round(),
            measure
                .of(PALETTE_TOP)
                .min((self.window.height - height).max(0.0)),
            width,
            height,
        )
    }
}

pub fn draw_field(
    field: &TextField,
    rect: Rect,
    unless_typed: &str,
    is_focused: bool,
    behind: Rgb,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let letters = on.measure.plain;
    let y = letters.top_within(rect.y, rect.height);

    let caret = on.of(2.0).max(1.0);

    let composing = if is_focused { on.composing } else { "" };
    let before = field.before_the_cursor();
    let after = &field.text[before.len()..];

    let text = [before, composing, after].concat();

    if text.is_empty() {
        let aside = 2.0 * caret;

        on.left(
            Rect {
                x: rect.x + aside,
                width: rect.width - aside,
                ..rect
            },
            unless_typed,
            Ink::of(wear.faint, behind),
        );
    }

    let composes_from = on.measure.width_of(before);
    let before = on.measure.width_of(&text[..before.len() + composing.len()]);
    let scrolled = (before + caret - rect.width).max(0.0);

    let outer = on.clip_within(rect);

    if is_focused
        && composing.is_empty()
        && let Some(selected) = field.selected()
    {
        let above = on.of(3.0);
        let top = y + letters.baseline - letters.capital - above;
        let tall = letters.capital + 2.0 * above;
        let start =
            (rect.x + on.measure.width_of(&field.text[..selected.start]) - scrolled).round();
        let end = (rect.x + on.measure.width_of(&field.text[..selected.end]) - scrolled).round();

        on.fill(
            Rect::new(start, top, (end - start).max(0.0), tall),
            mixed(behind, wear.accent, 0.35),
            on.of(3.0),
        );
    }

    on.write(rect.x - scrolled, y, &text, Ink::of(wear.text, behind));

    if is_focused {
        let above = on.of(3.0);
        let top = y + letters.baseline - letters.capital - above;
        let tall = letters.capital + 2.0 * above;
        let start = (rect.x + composes_from - scrolled).max(rect.x).round();
        let end = (rect.x + before - scrolled).round();

        on.typed_at = Some(Rect::new(start, top, caret, tall));
        on.fill(Rect::new(end, top, caret, tall), wear.accent_ink, 0.0);

        if !composing.is_empty() {
            let thin = on.thin();

            on.fill(
                Rect::new(start, top + tall - thin, end - start, thin),
                wear.accent_ink,
                0.0,
            );
        }
    }

    on.clip_to(outer);
}

fn draw_choice(
    rect: Rect,
    text: &str,
    is_the_deed: bool,
    is_chosen: bool,
    radius: f32,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let (behind, colour) = if is_the_deed {
        (wear.accent, wear.on_accent)
    } else {
        (wear.lifted, wear.text)
    };

    on.fill(rect, behind, radius);
    on.middle(rect, text, Ink::of(colour, behind));

    if is_chosen {
        on.ring(Glider::Answer, rect, radius);
    }
}

#[cfg(test)]
pub mod tests {
    use super::Room;
    use crate::{Chrome, ChromeLook, Measure, Rect, TabId, Tabs};

    pub const WINDOW: Rect = Rect::new(0.0, 0.0, 1000.0, 600.0);

    pub fn measure() -> Measure {
        Measure::like(1.0, 8.0, 17.0)
    }

    pub fn room(tabs: &Tabs, about: Option<TabId>) -> Room {
        let look = ChromeLook {
            can_maximize: true,
            can_minimize: true,
            ..ChromeLook::default()
        };
        let chrome = Chrome::laid_out(tabs, WINDOW, &measure(), look);
        Room::within(Some(&chrome), WINDOW, chrome.body).hung_from(Some(&chrome), about)
    }
}
