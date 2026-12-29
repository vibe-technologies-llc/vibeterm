mod message;
mod palette;
mod question;
mod search;

use vibeterm_config::Design;
use vibeterm_core::Rgb;

pub use self::{
    message::Message,
    palette::{Entry, Palette, Picked},
    question::{Answer, Question},
    search::{Search, Searched},
};
use crate::{Chrome, Glider, Ink, Measure, Part, Rect, Sketch, TabId, TextField};

const PALETTE_TOP: f32 = 56.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub design: Design,
    pub window: Rect,
    pub body: Rect,
    pub chrome: Rect,
    gap: Option<Rect>,
    from: Option<Rect>,
}

impl Room {
    pub fn within(chrome: Option<&Chrome>, design: Design, window: Rect, body: Rect) -> Self {
        Self {
            design,
            window,
            body,
            chrome: chrome.map_or(Rect::default(), |chrome| chrome.whole),
            gap: chrome.and_then(|chrome| chrome.gap),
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

    pub fn opposite(self, chrome: Option<&Chrome>, waiting: Option<TabId>) -> Self {
        let from = chrome
            .zip(waiting)
            .and_then(|(chrome, waiting)| chrome.part_rect(Part::Tab(waiting)));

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

    if field.text.is_empty() {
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

    let before = on.measure.width_of(field.before_the_cursor());
    let scrolled = (before + caret - rect.width).max(0.0);

    let outer = on.clip_within(rect);

    on.write(
        rect.x - scrolled,
        y,
        &field.text,
        Ink::of(wear.text, behind),
    );

    if is_focused {
        let above = on.of(3.0);

        on.fill(
            Rect::new(
                (rect.x + before - scrolled).round(),
                y + letters.baseline - letters.capital - above,
                caret,
                letters.capital + 2.0 * above,
            ),
            wear.accent_ink,
            0.0,
        );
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
    use vibeterm_config::Design;

    use super::Room;
    use crate::{Chrome, ChromeLook, Cover, Measure, Rect, Tabs};

    pub const WINDOW: Rect = Rect::new(0.0, 0.0, 1000.0, 600.0);

    pub fn measure() -> Measure {
        Measure::like(1.0, 8.0, 17.0)
    }

    pub fn room(design: Design, tabs: &Tabs, cover: Cover) -> Room {
        let look = ChromeLook {
            cover: Some(cover),
            can_maximize: true,
            can_minimize: true,
            ..ChromeLook::default()
        };
        let chrome = Chrome::laid_out(design, tabs, WINDOW, &measure(), look);
        let about = match cover {
            Cover::Question(tab) => tab,
            _ => None,
        };

        Room::within(Some(&chrome), design, WINDOW, chrome.body).hung_from(Some(&chrome), about)
    }
}
