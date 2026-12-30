use vibeterm_vk::{Painter, Patch, Sheet, Texels};

const GAP: u32 = 1;

#[derive(Clone, Copy, Debug)]
struct Shelf {
    top: u32,
    height: u32,
    right: u32,
}

#[derive(Clone, Debug, Default)]
struct Page {
    shelves: Vec<Shelf>,
    used: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub sheet: Sheet,
    pub page: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
}

#[derive(Debug)]
pub struct Atlas {
    coverage: Vec<Page>,
    coloured: Vec<Page>,
    frame: u64,
    dropped: Vec<(Sheet, u32)>,
}

impl Page {
    fn placed(&mut self, width: u32, height: u32, side: u32) -> Option<(u32, u32)> {
        let taken = (width + GAP, height + GAP);
        let rounded = taken.1.next_multiple_of(4);

        let shelf = self
            .shelves
            .iter_mut()
            .filter(|shelf| shelf.height >= taken.1 && shelf.right + taken.0 <= side)
            .filter(|shelf| shelf.height <= rounded + rounded / 2)
            .min_by_key(|shelf| shelf.height);

        if let Some(shelf) = shelf {
            let at = (shelf.right, shelf.top);

            shelf.right += taken.0;
            return Some(at);
        }

        let top = self
            .shelves
            .last()
            .map_or(0, |shelf| shelf.top + shelf.height);

        if top + rounded > side || taken.0 > side {
            return None;
        }

        self.shelves.push(Shelf {
            top,
            height: rounded,
            right: taken.0,
        });

        Some((0, top))
    }
}

impl Default for Atlas {
    fn default() -> Self {
        let pages = |sheet: Sheet| vec![Page::default(); sheet.pages() as usize];

        Self {
            coverage: pages(Sheet::Coverage),
            coloured: pages(Sheet::Coloured),
            frame: 1,
            dropped: Vec::new(),
        }
    }
}

impl Atlas {
    pub fn begin_a_frame(&mut self) {
        self.frame += 1;
    }

    pub fn touch(&mut self, slot: &Slot) {
        let frame = self.frame;

        self.pages(slot.sheet)[slot.page as usize].used = frame;
    }

    pub fn take_dropped(&mut self) -> Vec<(Sheet, u32)> {
        std::mem::take(&mut self.dropped)
    }

    pub fn empty(&mut self, sheet: Sheet, page: u32, painter: &mut Painter) {
        self.pages(sheet)[page as usize] = Page::default();
        painter.forget_what_was_put(sheet, page);
    }

    pub fn dropped(&self) -> &[(Sheet, u32)] {
        &self.dropped
    }

    pub fn has_dropped(&self) -> bool {
        !self.dropped.is_empty()
    }

    pub fn placed(
        &mut self,
        size: (u32, u32),
        texels: Texels<'_>,
        painter: &mut Painter,
    ) -> Option<Slot> {
        let sheet = texels.sheet();
        let (width, height) = size;

        let dropped = self.dropped.len();
        let (page, (x, y)) = self.room_for(sheet, width, height)?;

        if self.dropped.len() > dropped {
            painter.forget_what_was_put(sheet, page);
        }

        let slot = Slot {
            sheet,
            page,
            x,
            y,
            width,
            height,
            left: 0,
            top: 0,
        };

        painter.put(
            Patch {
                page,
                x,
                y,
                width,
                height,
            },
            texels,
        );
        self.touch(&slot);

        Some(slot)
    }

    fn room_for(&mut self, sheet: Sheet, width: u32, height: u32) -> Option<(u32, (u32, u32))> {
        let side = sheet.side();

        if width + GAP > side || height + 4 + GAP > side || width == 0 || height == 0 {
            return None;
        }

        for (page, held) in (0..).zip(self.pages(sheet)) {
            if let Some(at) = held.placed(width, height, side) {
                return Some((page, at));
            }
        }

        let (page, longest_unused) = (0..)
            .zip(self.pages(sheet))
            .min_by_key(|(_, page)| page.used)?;

        *longest_unused = Page::default();

        let at = longest_unused.placed(width, height, side)?;

        self.dropped.push((sheet, page));
        Some((page, at))
    }

    fn pages(&mut self, sheet: Sheet) -> &mut Vec<Page> {
        match sheet {
            Sheet::Coverage => &mut self.coverage,
            Sheet::Coloured => &mut self.coloured,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use vibeterm_vk::Sheet;

    use super::{Atlas, Slot};

    #[test]
    fn no_two_glyphs_share_a_texel_and_the_longest_unused_page_goes_first() {
        let mut atlas = Atlas::default();
        let mut taken = HashSet::new();
        let mut count = 0;

        while !atlas.has_dropped() {
            let (width, height) = (61 + count % 60, 90 + count % 37);

            let Some((page, (x, y))) = atlas.room_for(Sheet::Coloured, width, height) else {
                panic!("no room for a glyph");
            };

            if atlas.has_dropped() {
                assert_eq!(page, 1);

                break;
            }

            for (x, y) in [
                (x, y),
                (x + width - 1, y + height - 1),
                (x + width / 2, y + height / 2),
            ] {
                assert!(x < Sheet::Coloured.side() && y < Sheet::Coloured.side());
                assert!(taken.insert((page, x, y)));
            }

            count += 1;

            if page > 0 {
                atlas.begin_a_frame();
                atlas.touch(&Slot {
                    sheet: Sheet::Coloured,
                    page: 0,
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                    left: 0,
                    top: 0,
                });
            }
        }

        assert!(count > 100);
        assert_eq!(atlas.take_dropped(), [(Sheet::Coloured, 1)]);
    }

    #[test]
    fn a_glyph_larger_than_a_page_is_refused() {
        let mut atlas = Atlas::default();

        assert!(atlas.room_for(Sheet::Coverage, 5000, 10).is_none());
        assert!(atlas.room_for(Sheet::Coverage, 10, 5000).is_none());
        assert!(!atlas.has_dropped());
    }
}
