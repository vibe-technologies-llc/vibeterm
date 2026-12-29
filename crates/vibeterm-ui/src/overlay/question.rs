use vibeterm_config::Design;
use vibeterm_core::{Key, KeyEvent, Stroke};

use super::{Room, draw_choice};
use crate::{
    Along, Entrance, Glider, Icon, Ink, Measure, Rect, Size, Sketch,
    chrome::{draw_island, island_of, leave_island},
};

const NO: &str = "Keep";
const WIDTH: f32 = 300.0;
const PALETTE: f32 = 660.0;
const ISLAND: f32 = 460.0;
const PADDING: f32 = 14.0;
const BUTTON: f32 = 28.0;
const BESIDE: f32 = 13.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question<T> {
    pub asked: String,
    pub about: String,
    pub yes: String,
    pub means: T,
    says_yes: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    card: Rect,
    asked: Rect,
    about: Rect,
    yes: Rect,
    no: Rect,
}

impl<T> Question<T> {
    pub fn new(asked: String, about: String, yes: &str, means: T) -> Self {
        Self {
            asked,
            about,
            yes: yes.to_owned(),
            means,
            says_yes: true,
        }
    }

    pub fn typed(&mut self, event: &KeyEvent) -> Option<Answer> {
        if event.stroke == Stroke::Release {
            return None;
        }

        match event.key {
            Key::Escape | Key::Letter('n') => Some(Answer::No),
            Key::Letter('y') => Some(Answer::Yes),
            Key::Enter | Key::Letter(' ') if self.says_yes => Some(Answer::Yes),
            Key::Enter | Key::Letter(' ') => Some(Answer::No),

            Key::Tab | Key::Left | Key::Right => {
                self.says_yes = !self.says_yes;
                None
            }

            _ => None,
        }
    }

    pub fn answer_at(&self, x: f32, y: f32, room: &Room, measure: &Measure) -> Option<Answer> {
        let laid = self.laid_out(room, measure);

        if laid.yes.holds(x, y) {
            Some(Answer::Yes)
        } else if laid.no.holds(x, y) || !laid.card.holds(x, y) {
            Some(Answer::No)
        } else {
            None
        }
    }

    pub fn draw(&self, room: &Room, on: &mut Sketch<'_>) {
        let laid = self.laid_out(room, on.measure);
        let wear = *on.wear;

        match room.design {
            Design::Ledger => return self.draw_in_the_line(&laid, on),

            Design::Rail => {
                on.enter(Entrance::Question, (0.0, -8.0));
                on.fill(laid.card, wear.raised, on.of(9.0));
            }

            Design::Beside => {
                on.enter(Entrance::Question, (0.0, -6.0));

                if let Some(from) = room.from {
                    draw_the_hook(from, laid.card, on);
                }

                on.card(laid.card, wear.raised, on.of(10.0));
            }

            Design::Hairline => {
                on.enter(Entrance::Question, (0.0, -6.0));
                on.card(laid.card, wear.raised, on.of(12.0));
                on.icon_within(
                    Rect::new(
                        laid.card.x + on.of(12.0),
                        laid.card.y,
                        on.of(20.0),
                        laid.card.height,
                    ),
                    15.0,
                    Icon::Called,
                    wear.warning,
                    wear.raised,
                );
            }

            Design::Island => {
                draw_island(laid.card, on);
                on.enter(Entrance::Question, (0.0, 0.0));
            }
        }

        let radius = if room.design == Design::Island {
            laid.yes.height / 2.0
        } else {
            on.of(7.0)
        };

        on.left(laid.asked, &self.asked, Ink::of(wear.text, wear.raised));
        on.left(
            laid.about,
            &self.about,
            Ink::of(wear.faint, wear.raised).small(),
        );
        draw_choice(laid.yes, &self.yes, true, self.says_yes, radius, on);
        draw_choice(laid.no, NO, false, !self.says_yes, radius, on);
        on.entered();

        if room.design == Design::Island {
            leave_island(on);
        }
    }

    fn draw_in_the_line(&self, laid: &Laid, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let ink = Ink::of(wear.ground, wear.warning);

        on.enter(Entrance::Question, (0.0, 6.0));
        on.fill(laid.card, wear.warning, 0.0);
        on.left(laid.asked, &format!("{} {}", self.asked, self.about), ink);

        let answers = [
            (laid.yes, "y", self.yes.to_lowercase(), self.says_yes),
            (laid.no, "n", NO.to_lowercase(), !self.says_yes),
        ];

        for (rect, key, word, is_chosen) in answers {
            if is_chosen {
                on.gliding(Glider::Answer, Along::Across, rect, wear.ground, 0.0);
            }

            let ink = if is_chosen {
                Ink::of(wear.warning, wear.ground)
            } else {
                ink
            };
            let inner = Rect {
                x: rect.x + on.of(10.0),
                width: rect.width - on.of(20.0),
                ..rect
            };

            let taken = on.left(inner, key, ink.bold()) + on.of(6.0);

            on.left(
                Rect {
                    x: inner.x + taken,
                    width: inner.width - taken,
                    ..inner
                },
                &word,
                ink,
            );
        }

        on.entered();
    }

    fn laid_out(&self, room: &Room, measure: &Measure) -> Laid {
        let padding = measure.of(PADDING);
        let line = measure.plain.height + measure.of(3.0);
        let button = |text: &str| measure.width_of(text) + 2.0 * measure.of(BESIDE);
        let tall = measure.of(BUTTON).max(measure.plain.height + 4.0);
        let gap = measure.of(8.0);
        let yes = button(&self.yes);
        let no = button(NO);

        match (room.design, room.gap) {
            (Design::Rail, Some(gap)) => {
                let inset = measure.of(12.0);
                let left = gap.x + inset;

                Laid::in_a_column(gap, left, gap.y + measure.of(6.0), line, (yes, no), tall)
            }

            (Design::Ledger, Some(whole)) => {
                let key = measure.width_of("y") + measure.of(6.0) + 2.0 * measure.of(10.0);
                let yes = measure.width_of(&self.yes) + key;
                let no = measure.width_of(NO) + key;
                let left = whole.x + measure.of(9.0);
                let no = Rect::new(whole.right() - no, whole.y, no, whole.height);

                let yes = Rect::new(no.x - yes, whole.y, yes, whole.height);

                Laid {
                    card: whole,
                    asked: Rect::new(left, whole.y, yes.x - left, whole.height),
                    about: Rect::default(),
                    yes,
                    no,
                }
            }

            (Design::Hairline, _) => {
                let height = measure.of(50.0).max(2.0 * line);
                let card = room.palette(PALETTE, height, measure);

                Laid::in_a_row(card, measure.of(42.0), line, (yes, no), tall, gap, padding)
            }

            (Design::Island, _) => {
                let height = 2.0 * line + 2.0 * padding;
                let card = island_of(measure.of(ISLAND), height, room.window, measure);

                Laid::in_a_row(card, measure.of(18.0), line, (yes, no), tall, gap, padding)
            }

            _ => {
                let width = measure
                    .of(WIDTH)
                    .max(measure.width_in(Size::Small, &self.about) + 2.0 * padding)
                    .min(room.window.width - 2.0 * gap)
                    .round();
                let height = 2.0 * line + tall + 2.5 * padding;
                let middle = room
                    .from
                    .map_or(room.window.width / 2.0, |from| from.x + from.width / 2.0);

                let left = (middle - measure.of(60.0))
                    .min(room.window.width - gap - width)
                    .max(gap)
                    .round();
                let top = room.from.map_or(room.body.y, |from| from.bottom());

                let card = Rect::new(
                    left,
                    top.max(room.body.y) + measure.of(5.0),
                    width,
                    height.round(),
                );

                Laid::in_a_column(
                    card,
                    card.x + padding,
                    card.y + padding,
                    line,
                    (yes, no),
                    tall,
                )
            }
        }
    }
}

impl Laid {
    fn in_a_column(
        card: Rect,
        left: f32,
        top: f32,
        line: f32,
        (yes, no): (f32, f32),
        tall: f32,
    ) -> Self {
        let width = (card.right() - (left - card.x) - left).max(0.0);
        let buttons = (top + 2.0 * line + (left - card.x) * 0.5).round();
        let gap = (tall / 4.0).round();

        Self {
            card,
            asked: Rect::new(left, top, width, line),
            about: Rect::new(left, top + line, width, line),
            yes: Rect::new(left, buttons, yes, tall),
            no: Rect::new(left + yes + gap, buttons, no, tall),
        }
    }

    fn in_a_row(
        card: Rect,
        left: f32,
        line: f32,
        (yes, no): (f32, f32),
        tall: f32,
        gap: f32,
        padding: f32,
    ) -> Self {
        let top = (card.y + (card.height - 2.0 * line) / 2.0).round();
        let button = (card.y + (card.height - tall) / 2.0).round();
        let no = Rect::new(card.right() - padding - no, button, no, tall);

        let yes = Rect::new(no.x - gap - yes, button, yes, tall);
        let left = card.x + left;

        let width = (yes.x - gap - left).max(0.0);

        Self {
            card,
            asked: Rect::new(left, top, width, line),
            about: Rect::new(left, top + line, width, line),
            yes,
            no,
        }
    }
}

fn draw_the_hook(from: Rect, card: Rect, on: &mut Sketch<'_>) {
    let width = on.of(16.0);
    let tall = on.of(5.0);
    let radius = on.of(3.0);

    let hook = Rect::new(
        (from.x + (from.width - width) / 2.0)
            .clamp(card.x + on.of(8.0), card.right() - width - on.of(8.0))
            .round(),
        card.y - tall,
        width,
        tall + radius,
    );

    on.fill(hook, on.wear.warning, radius);
}

#[cfg(test)]
mod tests {
    use vibeterm_config::Design;
    use vibeterm_core::{Key, KeyEvent, Modifiers};
    use vibeterm_theme::Catalog;

    use super::{Answer, Question};
    use crate::{
        Cover, Pane, Sketch, Tab, Tabs, Wear,
        overlay::tests::{WINDOW, measure, room},
    };

    fn press(key: Key) -> KeyEvent {
        KeyEvent::pressed(key, Modifiers::NONE)
    }

    #[test]
    fn in_every_design_a_question_is_answered_by_key_and_by_pointer() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();

        let mut tabs = Tabs::with_one("one".to_owned());

        tabs.open_beside_the_focused(Tab::of(Pane::new("two".to_owned())));

        for design in Design::ALL {
            for about in [None, Some(tabs.focused().id)] {
                let room = room(design, &tabs, Cover::Question(about));
                let mut question = Question::new(
                    "Close?".to_owned(),
                    "cargo is still running.".to_owned(),
                    "Close",
                    (),
                );

                let laid = question.laid_out(&room, &measure);
                let answer = |x: f32, y: f32| question.answer_at(x + 1.0, y + 1.0, &room, &measure);

                assert_eq!(answer(laid.yes.x, laid.yes.y), Some(Answer::Yes));
                assert_eq!(answer(laid.no.x, laid.no.y), Some(Answer::No));
                assert_eq!(answer(laid.asked.x, laid.asked.y), None, "{design:?}");
                assert_eq!(laid.yes.shared_with(&WINDOW), laid.yes, "{design:?}");
                assert_eq!(laid.no.shared_with(&WINDOW), laid.no, "{design:?}");
                assert!(laid.asked.width >= measure.width_of("Close?"));

                question.draw(&room, &mut Sketch::new(&wear, &measure));

                assert_eq!(question.typed(&press(Key::Tab)), None);
                assert_eq!(question.typed(&press(Key::Enter)), Some(Answer::No));
                assert_eq!(question.typed(&press(Key::Tab)), None);
                assert_eq!(question.typed(&press(Key::Enter)), Some(Answer::Yes));
                assert_eq!(question.typed(&press(Key::Escape)), Some(Answer::No));
            }
        }
    }
}
