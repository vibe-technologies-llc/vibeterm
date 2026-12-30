use std::{collections::HashMap, sync::Arc};

use vibeterm_font::{
    Face, Fonts, Glyph, Ink, Lettering, Manner, Metrics, Set, Typeface, Typesetter,
};
use vibeterm_ui::Icon;
use vibeterm_vk::{Painter, Sheet, Texels};

use crate::{
    atlas::{Atlas, Slot},
    icons,
};

const ASCII: usize = 128;
const MOST_JOINED: usize = 4096;
const MANNERS: usize = 4;
const NOT_A_LETTER: &str = "\u{fffd}";

type Kept = Option<Slot>;
type Lettered = (char, Manner, Room);
type Joined = Option<Arc<[(u16, Kept)]>>;

pub struct Glyphs {
    fonts: Arc<Fonts>,
    typesetter: Typesetter,
    ascii: Vec<Option<Kept>>,
    letters: HashMap<Lettered, Kept>,
    recent: Recent,
    signs: HashMap<(u16, Manner, u8), Kept>,
    clusters: HashMap<(Box<str>, Manner, Room), Kept>,
    icons: HashMap<(Icon, u32), Kept>,
    joined: HashMap<(Box<str>, Manner), Joined>,
    joins: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Room {
    OneCell,
    OneCellAndABlankOne,
    TwoCells,
}

impl Room {
    pub fn of(cells: usize) -> Self {
        if cells > 1 {
            Self::TwoCells
        } else {
            Self::OneCell
        }
    }

    fn cells(self) -> u32 {
        if self == Self::TwoCells { 2 } else { 1 }
    }
}

#[derive(Default)]
struct Recent(Vec<Option<(Lettered, Kept)>>);

impl Recent {
    const PLACES: usize = 1 << 10;

    fn place_of((letter, manner, room): Lettered) -> usize {
        const APART: usize = 331;

        (letter as usize + APART * (manner as usize * 3 + room as usize)) % Self::PLACES
    }

    fn get(&self, key: &Lettered) -> Option<&Kept> {
        self.0
            .get(Self::place_of(*key))?
            .as_ref()
            .filter(|(held, _)| held == key)
            .map(|(_, kept)| kept)
    }

    fn keep(&mut self, key: Lettered, kept: Kept) {
        if self.0.is_empty() {
            self.0.resize(Self::PLACES, None);
        }

        self.0[Self::place_of(key)] = Some((key, kept));
    }
}

pub struct Setting<'a> {
    pub atlas: &'a mut Atlas,
    pub painter: &'a mut Painter,
}

impl Glyphs {
    pub fn new(fonts: Arc<Fonts>, typeface: Typeface, lettering: Lettering, joins: bool) -> Self {
        Self {
            fonts,
            typesetter: Typesetter::new(typeface, lettering),
            ascii: vec![None; ASCII * MANNERS],
            letters: HashMap::new(),
            recent: Recent::default(),
            signs: HashMap::new(),
            clusters: HashMap::new(),
            icons: HashMap::new(),
            joined: HashMap::new(),
            joins,
        }
    }

    pub fn metrics(&self) -> Metrics {
        self.typesetter.metrics()
    }

    pub fn forget_page(&mut self, sheet: Sheet, page: u32) {
        let is_there =
            |kept: &Kept| kept.is_some_and(|slot| slot.sheet == sheet && slot.page == page);

        for kept in &mut self.ascii {
            if kept.as_ref().is_some_and(is_there) {
                *kept = None;
            }
        }

        self.recent = Recent::default();
        self.letters.retain(|_, kept| !is_there(kept));
        self.signs.retain(|_, kept| !is_there(kept));
        self.clusters.retain(|_, kept| !is_there(kept));
        self.icons.retain(|_, kept| !is_there(kept));
        self.joined.retain(|_, joined| {
            joined
                .as_ref()
                .is_none_or(|joined| !joined.iter().any(|(_, kept)| is_there(kept)))
        });
    }

    pub fn known_plain(
        &self,
        letter: char,
        manner: Manner,
        with: &mut Setting<'_>,
    ) -> Option<Option<&Slot>> {
        if !letter.is_ascii() {
            return None;
        }

        self.ascii[manner as usize * ASCII + letter as usize]
            .as_ref()
            .map(|kept| touched(kept, with))
    }

    pub fn letter(
        &mut self,
        letter: char,
        manner: Manner,
        room: Room,
        with: &mut Setting<'_>,
    ) -> Option<&Slot> {
        let written = &mut [0; 4];

        if letter.is_ascii() {
            let place = manner as usize * ASCII + letter as usize;

            if self.ascii[place].is_none() {
                self.ascii[place] = Some(self.set(letter.encode_utf8(written), manner, room, with));
            }

            return touched(self.ascii[place].as_ref()?, with);
        }

        let key = (letter, manner, room);

        if self.recent.get(&key).is_none() {
            let known = self.letters.get(&key).copied();
            let kept =
                known.unwrap_or_else(|| self.set(letter.encode_utf8(written), manner, room, with));

            if known.is_none() {
                self.letters.insert(key, kept);
            }

            self.recent.keep(key, kept);
        }

        touched(self.recent.get(&key)?, with)
    }

    pub fn sign(
        &mut self,
        glyph: u16,
        manner: Manner,
        (part, parts): (u8, f32),
        with: &mut Setting<'_>,
    ) -> Kept {
        if let Some(kept) = self.signs.get(&(glyph, manner, part)) {
            return touched(kept, with).copied();
        }

        let set = self
            .typesetter
            .set_sign(glyph, manner, f32::from(part) / parts)
            .and_then(|glyph| placed(&glyph, with));

        self.signs.insert((glyph, manner, part), set);
        set
    }

    pub fn cluster(
        &mut self,
        letter: char,
        joined: &str,
        manner: Manner,
        room: Room,
        with: &mut Setting<'_>,
    ) -> Kept {
        if joined.is_empty() {
            return self.letter(letter, manner, room, with).copied();
        }

        let key = (format!("{letter}{joined}").into_boxed_str(), manner, room);

        if let Some(kept) = self.clusters.get(&key) {
            return touched(kept, with).copied();
        }

        let set = self.set(&key.0, manner, room, with);

        self.clusters.insert(key, set);
        set
    }

    pub fn joins(&self) -> bool {
        self.joins
    }

    pub fn joined(&mut self, run: &str, manner: Manner, with: &mut Setting<'_>) -> Joined {
        let key = (Box::from(run), manner);

        if let Some(joined) = self.joined.get(&key) {
            for (_, kept) in joined.iter().flat_map(|joined| joined.iter()) {
                touched(kept, with);
            }

            return joined.clone();
        }

        let joined: Joined = self.typesetter.set_joined(run, manner).map(|glyphs| {
            glyphs
                .iter()
                .map(|(column, glyph)| (*column, placed(glyph, with)))
                .collect()
        });

        if self.joined.len() == MOST_JOINED {
            self.joined.clear();
        }

        self.joined.insert(key, joined.clone());
        joined
    }

    pub fn icon(&mut self, icon: Icon, side: u32, with: &mut Setting<'_>) -> Kept {
        if let Some(kept) = self.icons.get(&(icon, side)) {
            return touched(kept, with).copied();
        }

        let pixels = icons::drawn(icon, side);
        let slot = with
            .atlas
            .placed((side, side), Texels::Coverage(&pixels), with.painter);

        self.icons.insert((icon, side), slot);
        slot
    }

    fn set(&mut self, cluster: &str, manner: Manner, room: Room, with: &mut Setting<'_>) -> Kept {
        let set = match self.typesetter.set(cluster, manner, room.cells()) {
            Set::NotInTheFont => self.set_elsewhere(cluster, manner, room),
            set => set,
        };

        let Set::Glyph(glyph) = set else {
            return None;
        };

        placed(&glyph, with)
    }

    fn set_elsewhere(&mut self, cluster: &str, manner: Manner, room: Room) -> Set {
        let own = Arc::clone(self.typesetter.typeface().face(manner));
        let has_the_letter = cluster.chars().next().is_some_and(|first| own.has(first));

        let another = self
            .covering(cluster, manner, room)
            .filter(|face| !has_the_letter || face.has_all_seen_of(cluster));

        if let Some(face) = another {
            return self.set_by_another(&face, cluster, room);
        }

        if has_the_letter {
            return self.typesetter.set_in(&own, cluster, room.cells());
        }

        self.covering(NOT_A_LETTER, manner, room)
            .map_or(Set::Blank, |face| {
                self.set_by_another(&face, NOT_A_LETTER, room)
            })
    }

    fn covering(&self, cluster: &str, manner: Manner, room: Room) -> Option<Arc<Face>> {
        let fallback = self.typesetter.typeface().fallback();

        self.fonts
            .covering(cluster, manner, room == Room::TwoCells, fallback)
    }

    fn set_by_another(&mut self, face: &Arc<Face>, cluster: &str, room: Room) -> Set {
        let symbol = symbol_in(cluster).filter(|_| room != Room::TwoCells && !face.is_coloured());

        match symbol {
            Some(symbol) => {
                self.typesetter
                    .set_a_symbol(face, symbol, room == Room::OneCellAndABlankOne)
            }

            None => self.typesetter.set_in(face, cluster, room.cells()),
        }
    }
}

fn symbol_in(cluster: &str) -> Option<char> {
    const AS_TEXT: char = '\u{fe0e}';

    let mut letters = cluster.chars().filter(|letter| *letter != AS_TEXT);

    let first = letters.next()?;

    (letters.next().is_none() && !first.is_alphanumeric()).then_some(first)
}

fn placed(glyph: &Glyph, with: &mut Setting<'_>) -> Kept {
    let texels = match glyph.ink {
        Ink::Coverage => Texels::Coverage(&glyph.pixels),
        Ink::LinearPremultipliedSrgb => Texels::LinearPremultipliedSrgb(&glyph.pixels),
    };
    let slot = with
        .atlas
        .placed((glyph.width, glyph.height), texels, with.painter)?;

    Some(Slot {
        left: glyph.left,
        top: glyph.top,
        ..slot
    })
}

fn touched<'a>(kept: &'a Kept, with: &mut Setting<'_>) -> Option<&'a Slot> {
    let slot = kept.as_ref()?;

    with.atlas.touch(slot);
    Some(slot)
}

#[cfg(test)]
mod tests {
    use std::{env, sync::Arc};

    use vibeterm_font::{Error, Fonts, Lettering, Manner, Set};

    use super::{Glyphs, Room};

    fn glyphs() -> Option<Glyphs> {
        let is_required = env::var_os("VIBETERM_FONT_TESTS").is_some_and(|said| said == "required");
        let fonts = Arc::new(Fonts::installed());

        let typeface = match fonts.monospace() {
            Err(Error::NoMonospace) if !is_required => return None,
            found => found.unwrap(),
        };

        Some(Glyphs::new(fonts, typeface, Lettering::of(20.0), false))
    }

    #[test]
    fn an_accent_no_font_covers_falls_back_to_the_letter_in_the_own_font() {
        let Some(mut glyphs) = glyphs() else {
            return;
        };

        let bare = glyphs.typesetter.set("a", Manner::Plain, 1);
        let replacement = glyphs.set_elsewhere("\u{10ffff}", Manner::Plain, Room::OneCell);
        let uncovered = glyphs.set_elsewhere("a\u{10ffff}", Manner::Plain, Room::OneCell);

        assert!(matches!(bare, Set::Glyph(_)));
        assert_eq!(uncovered, bare);
        assert_ne!(uncovered, replacement);
    }

    #[test]
    fn a_letter_only_another_font_has_is_drawn_there_though_none_has_its_mark() {
        let Some(mut glyphs) = glyphs() else {
            return;
        };
        let own = Arc::clone(glyphs.typesetter.typeface().face(Manner::Plain));

        let elsewhere = ('\u{0900}'..='\u{0dff}')
            .chain('\u{3041}'..='\u{3096}')
            .find(|letter| {
                !own.has(*letter)
                    && glyphs
                        .covering(&letter.to_string(), Manner::Plain, Room::OneCell)
                        .is_some()
            });

        let Some(letter) = elsewhere else {
            return;
        };

        let marked = format!("{letter}\u{10ffff}");
        let replacement = glyphs.set_elsewhere("\u{10ffff}", Manner::Plain, Room::OneCell);
        let set = glyphs.set_elsewhere(&marked, Manner::Plain, Room::OneCell);

        assert!(matches!(set, Set::Glyph(_)));
        assert_ne!(set, replacement);
    }

    #[test]
    fn an_accent_another_font_covers_is_drawn_with_its_letter_there() {
        let Some(mut glyphs) = glyphs() else {
            return;
        };
        let own = Arc::clone(glyphs.typesetter.typeface().face(Manner::Plain));

        let found = ('\u{0300}'..='\u{033f}')
            .chain('\u{0345}'..='\u{034e}')
            .chain('\u{0350}'..='\u{036f}')
            .chain('\u{1dc0}'..='\u{1dff}')
            .chain('\u{20d0}'..='\u{20ff}')
            .find_map(|mark| {
                if own.has(mark) {
                    return None;
                }

                let cluster = format!("q{mark}");
                let fallback = Arc::clone(glyphs.typesetter.typeface().fallback());

                glyphs
                    .fonts
                    .covering(&cluster, Manner::Plain, false, &fallback)
                    .filter(|face| face.has_all_seen_of(&cluster))
                    .map(|_| cluster)
            });

        let Some(cluster) = found else {
            return;
        };

        let bare = glyphs.typesetter.set("q", Manner::Plain, 1);
        let set = glyphs.typesetter.set(&cluster, Manner::Plain, 1);
        let elsewhere = glyphs.set_elsewhere(&cluster, Manner::Plain, Room::OneCell);

        assert_eq!(set, Set::NotInTheFont);
        assert!(matches!(elsewhere, Set::Glyph(_)));
        assert_ne!(elsewhere, bare);
    }
}
