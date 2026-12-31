use vibeterm_core::{GridSize, NamedPointer, Position};

use crate::{Grid, Pen, charset::Charset};

const DEEPEST_KEYBOARD: usize = 32;
const DEEPEST_POINTER: usize = 32;
const SETS: usize = 4;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub at: Position,
    pub pen: Pen,
    pub wraps_next: bool,
    pub by_origin: bool,
    pub sets: [Charset; SETS],
    pub set: usize,
}

impl Cursor {
    pub fn charset(&self) -> Charset {
        self.sets[self.set]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Margins {
    pub top: u16,
    pub bottom: u16,
    pub left: u16,
    pub right: u16,
}

impl Margins {
    pub fn whole(size: GridSize) -> Self {
        Self {
            top: 0,
            bottom: size.rows.get() - 1,
            left: 0,
            right: size.columns.get() - 1,
        }
    }

    pub fn holds(&self, position: Position) -> bool {
        (self.top..=self.bottom).contains(&position.row)
            && (self.left..=self.right).contains(&position.column)
    }
}

#[derive(Debug)]
pub struct Screen {
    pub grid: Grid,
    pub cursor: Cursor,
    pub saved: Cursor,
    pub keyboard: Vec<u8>,
    pub pointers: Vec<Option<NamedPointer>>,
}

impl Screen {
    pub fn new(size: GridSize) -> Self {
        Self {
            grid: Grid::new(size),
            cursor: Cursor::default(),
            saved: Cursor::default(),
            keyboard: Vec::new(),
            pointers: Vec::new(),
        }
    }

    pub fn keyboard_flags(&self) -> u8 {
        self.keyboard.last().copied().unwrap_or(0)
    }

    pub fn push_keyboard(&mut self, flags: u8) {
        if self.keyboard.len() == DEEPEST_KEYBOARD {
            self.keyboard.remove(0);
        }

        self.keyboard.push(flags);
    }

    pub fn pop_keyboard(&mut self, count: u16) {
        let left = self.keyboard.len().saturating_sub(usize::from(count));

        self.keyboard.truncate(left);
    }

    pub fn set_keyboard(&mut self, flags: u8, how: u16) {
        let now = self.keyboard_flags();
        let flags = match how {
            2 => now | flags,
            3 => now & !flags,
            _ => flags,
        };

        match self.keyboard.last_mut() {
            Some(last) => *last = flags,
            None => self.keyboard.push(flags),
        }
    }

    pub fn pointer(&self) -> Option<NamedPointer> {
        self.pointers.last().copied().flatten()
    }

    pub fn set_pointer(&mut self, pointer: Option<NamedPointer>) {
        match self.pointers.last_mut() {
            Some(last) => *last = pointer,
            None => self.pointers.push(pointer),
        }
    }

    pub fn push_pointer(&mut self, pointer: NamedPointer) {
        if self.pointers.len() == DEEPEST_POINTER {
            self.pointers.remove(0);
        }

        self.pointers.push(Some(pointer));
    }

    pub fn pop_pointer(&mut self) {
        self.pointers.pop();
    }
}
