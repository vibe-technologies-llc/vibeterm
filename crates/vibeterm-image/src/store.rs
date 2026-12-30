use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use vibeterm_core::PixelSize;

use crate::{
    Picture,
    job::Job,
    kitty::{Action, Command},
};

const MOST_BYTES_HELD: usize = 320 << 20;
const MOST_BYTES_SENT: usize = 550 << 20;
const MOST_PICTURES: usize = 4096;
const FIRST_NOT_NAMED: u32 = 1 << 31;

static SERIALS: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug)]
pub struct Stored {
    pub serial: u64,
    pub number: u32,
    pub picture: Arc<Picture>,
    seen: u64,
}

impl Stored {
    pub fn size(&self) -> PixelSize {
        self.picture.size()
    }
}

#[derive(Debug, Default)]
pub struct Store {
    pictures: BTreeMap<u32, Stored>,
    arriving: Option<Command>,
    held: usize,
    unnamed: u32,
    sights: u64,
}

impl Store {
    pub fn arrived(&mut self, command: Command) -> Option<Job> {
        let Some(mut whole) = self.arriving.take() else {
            return self.begun(command);
        };

        let is_another = command.action != Action::default()
            && command.action != whole.action
            && command.picture != 0;

        if is_another {
            return self.begun(command);
        }

        if whole.payload.len() + command.payload.len() > MOST_BYTES_SENT {
            return None;
        }

        whole.payload.extend_from_slice(&command.payload);
        whole.goes_on = command.goes_on;

        self.begun(whole)
    }

    pub fn arrived_whole(&mut self, command: Command) -> Job {
        self.arriving = None;
        Job { command }
    }

    pub fn is_receiving(&self) -> bool {
        self.arriving.is_some()
    }

    pub fn give_up_what_arrives(&mut self) {
        self.arriving = None;
    }

    pub fn keep(&mut self, command: &Command, picture: Picture) -> u32 {
        let id = match (command.picture, command.number) {
            (0, _) => self.free_id(),
            (id, _) => id,
        };

        self.drop(id);
        self.sights += 1;
        self.held += picture.rgba().len();
        self.pictures.insert(
            id,
            Stored {
                serial: SERIALS.fetch_add(1, Ordering::Relaxed),
                number: command.number,
                picture: Arc::new(picture),
                seen: self.sights,
            },
        );
        self.drop_what_is_over(id);

        id
    }

    pub fn get(&self, id: u32) -> Option<&Stored> {
        self.pictures.get(&id)
    }

    pub fn see(&mut self, id: u32) -> Option<&Stored> {
        self.sights += 1;

        let stored = self.pictures.get_mut(&id)?;

        stored.seen = self.sights;
        Some(stored)
    }

    pub fn numbered(&self, number: u32) -> Option<u32> {
        if number == 0 {
            return None;
        }

        self.pictures
            .iter()
            .filter(|(_, stored)| stored.number == number)
            .max_by_key(|(_, stored)| stored.serial)
            .map(|(id, _)| *id)
    }

    pub fn ids(&self) -> impl Iterator<Item = u32> {
        self.pictures.keys().copied()
    }

    pub fn drop(&mut self, id: u32) {
        if let Some(dropped) = self.pictures.remove(&id) {
            self.held -= dropped.picture.rgba().len();
        }
    }

    pub fn clear(&mut self) {
        self.pictures.clear();
        self.arriving = None;
        self.held = 0;
    }

    fn begun(&mut self, command: Command) -> Option<Job> {
        if command.goes_on {
            self.arriving = Some(command);
            return None;
        }

        Some(Job { command })
    }

    fn free_id(&mut self) -> u32 {
        loop {
            let id = FIRST_NOT_NAMED | self.unnamed;

            self.unnamed = (self.unnamed + 1) % FIRST_NOT_NAMED;

            if !self.pictures.contains_key(&id) {
                return id;
            }
        }
    }

    fn drop_what_is_over(&mut self, kept: u32) {
        while self.held > MOST_BYTES_HELD || self.pictures.len() > MOST_PICTURES {
            let longest_unseen = self
                .pictures
                .iter()
                .filter(|(id, _)| **id != kept)
                .min_by_key(|(_, stored)| stored.seen)
                .map(|(id, _)| *id);

            let Some(id) = longest_unseen else {
                return;
            };

            self.drop(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::PixelSize;

    use super::{MOST_BYTES_HELD, Store};
    use crate::{
        Picture,
        kitty::{Command, Format},
    };

    fn sent(text: &[u8]) -> Command {
        Command::read(text).unwrap()
    }

    fn of_mebibytes(count: u32) -> Picture {
        let size = PixelSize {
            width: 512,
            height: 512 * count,
        };

        Picture::from_rgba(size, vec![0; (count as usize) << 20]).unwrap()
    }

    #[test]
    fn a_picture_sent_in_pieces_is_whole_at_the_last() {
        let mut store = Store::default();

        assert_eq!(store.arrived(sent(b"Ga=T,i=3,f=100,m=1;AAAA")), None);
        assert_eq!(store.arrived(sent(b"Gm=1;BBBB")), None);

        let job = store.arrived(sent(b"Gm=0;CC==")).unwrap();

        assert_eq!(job.command.payload, b"AAAABBBBCC==");
        assert_eq!(job.command.picture, 3);
        assert!(!store.is_receiving());
    }

    #[test]
    fn a_whole_picture_drops_what_was_arriving_and_a_stray_piece_after_does_not_end_it() {
        let mut store = Store::default();

        assert_eq!(store.arrived(sent(b"Ga=T,i=3,f=100,m=1;AAAA")), None);
        assert!(store.is_receiving());

        let whole = store.arrived_whole(Command {
            format: Format::Sixel,
            payload: b"sixel".to_vec(),
            ..Command::default()
        });

        assert!(!store.is_receiving());
        assert_eq!(whole.command.format, Format::Sixel);
        assert_eq!(whole.command.payload, b"sixel");

        let stray = store.arrived(sent(b"Gm=0;CC==")).unwrap();

        assert_eq!(stray.command.picture, 0);
        assert_eq!(stray.command.payload, b"CC==");
        assert!(stray.done().picture.is_err());
    }

    #[test]
    fn the_picture_unseen_for_longest_goes_when_there_are_too_many() {
        let mut store = Store::default();
        let each = 16;
        let fitting = (MOST_BYTES_HELD >> 20) as u32 / each;

        for id in 1..=fitting {
            store.keep(
                &Command {
                    picture: id,
                    ..Command::default()
                },
                of_mebibytes(each),
            );
        }

        assert!(store.see(1).is_some());

        store.keep(&sent(b"Gi=999"), of_mebibytes(each));

        assert!(store.get(1).is_some());
        assert!(store.get(2).is_none());
        assert!(store.get(999).is_some());
    }

    #[test]
    fn a_picture_not_named_gets_an_id_of_its_own_and_is_found_by_its_number() {
        let mut store = Store::default();

        let first = store.keep(&sent(b"GI=7"), of_mebibytes(1));
        let second = store.keep(&sent(b"GI=7"), of_mebibytes(1));

        assert_ne!(first, second);
        assert_eq!(store.numbered(7), Some(second));
        assert_eq!(store.numbered(8), None);
    }

    #[test]
    fn zero_names_no_picture_in_the_store() {
        let mut store = Store::default();

        store.keep(&sent(b"Gi=1"), of_mebibytes(1));

        assert_eq!(store.numbered(0), None);
    }
}
