use std::str::{self, Utf8Error};

const MOST_PARAMETERS: usize = 32;
const MOST_INTERMEDIATES: usize = 2;
const LONGEST_COMMAND: usize = 32 << 20;
const LONGEST_PICTURE: usize = 1 << 23;
const KEPT_BETWEEN_STRINGS: usize = 1 << 16;
const LONGEST_LETTER: usize = 4;
const HIGHEST_VALUE: u32 = u16::MAX as u32;
const CANCEL: u8 = 0x18;
const SUBSTITUTE: u8 = 0x1a;
pub(crate) const ESCAPE: u8 = 0x1b;
const BELL: u8 = 0x07;
const DELETE: u8 = 0x7f;
const IN_EACH_BYTE: u64 = 0x0101_0101_0101_0101;
const HIGHEST_BITS: u64 = IN_EACH_BYTE * 0x80;
const NOT_A_LETTER: &str = "\u{fffd}";
const BETWEEN_SKIMS: usize = 512;
const LONGEST_REST: u32 = 5;

pub trait Actor {
    fn text(&mut self, run: &str);
    fn plain_text(&mut self, run: &[u8]);
    fn control(&mut self, control: u8);
    fn escape(&mut self, intermediates: &[u8], last: u8);
    fn control_sequence(&mut self, sequence: &Sequence);
    fn device_string(&mut self, sequence: &Sequence, data: &[u8]);
    fn system_command(&mut self, command: &[u8], ended_by_bell: bool);
    fn application_command(&mut self, command: &[u8]);

    fn skim_whole_lines(&mut self, _bytes: &[u8]) -> Skimmed {
        Skimmed::default()
    }

    fn wants_a_pause(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skimmed {
    pub taken: usize,
    pub looked_at: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Parameters {
    values: [u32; MOST_PARAMETERS],
    are_said: u32,
    are_joined_to_the_last: u32,
    count: usize,
}

impl Parameters {
    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn said(&self, place: usize) -> Option<u16> {
        self.values
            .get(place)
            .filter(|_| self.are_said >> place & 1 != 0)
            .map(|value| *value as u16)
    }

    pub fn or(&self, place: usize, unless_said: u16) -> u16 {
        self.said(place).unwrap_or(unless_said)
    }

    pub fn count(&self, place: usize) -> u16 {
        self.or(place, 1).max(1)
    }

    pub fn or_nothing(&self, place: usize) -> u16 {
        self.values
            .get(place)
            .filter(|_| place < self.count)
            .map_or(0, |value| *value as u16)
    }

    pub fn joined_to(&self, place: usize) -> &[u32] {
        let first = place + 1;
        let joined = u64::from(self.are_joined_to_the_last) >> first;

        let end = (first + joined.trailing_ones() as usize).min(self.count);

        &self.values[first.min(end)..end]
    }

    pub fn group_after(&self, place: usize) -> usize {
        place + 1 + self.joined_to(place).len()
    }

    pub fn first_of_each_group(&self) -> impl Iterator<Item = u16> {
        let mut place = 0;

        std::iter::from_fn(move || {
            while place < self.count {
                let first = self.said(place);

                place = self.group_after(place);

                if first.is_some() {
                    return first;
                }
            }

            None
        })
    }

    pub fn read_again(&mut self, bytes: &[u8]) -> usize {
        self.clear();

        let read = self.read(bytes);

        self.finish();
        read
    }

    fn read(&mut self, bytes: &[u8]) -> usize {
        let mut read = 0;

        loop {
            let begun = read;
            let mut value = 0;

            while let Some(digit @ 0..=9) = bytes.get(read).map(|byte| byte.wrapping_sub(b'0')) {
                value = (value * 10 + u32::from(digit)).min(HIGHEST_VALUE);
                read += 1;
            }

            if read > begun {
                self.say(value);
            }

            let Some(separator @ (b';' | b':')) = bytes.get(read) else {
                return read;
            };

            self.separate(*separator == b':');
            read += 1;
        }
    }

    fn say(&mut self, value: u32) {
        self.count = self.count.max(1);

        if let Some(place) = self.values.get_mut(self.count - 1) {
            *place = value;
            self.are_said |= 1 << (self.count - 1);
        }
    }

    fn digit(&mut self, digit: u8) {
        self.count = self.count.max(1);

        let so_far = u32::from(self.or_nothing(self.count - 1));
        let longer = so_far * 10 + u32::from(digit - b'0');

        self.say(longer.min(HIGHEST_VALUE));
    }

    fn separate(&mut self, joined: bool) {
        self.count = self.count.max(1);

        if self.count >= MOST_PARAMETERS {
            self.count = MOST_PARAMETERS + 1;
            return;
        }

        if joined {
            self.are_joined_to_the_last |= 1 << self.count;
        }

        self.values[self.count] = 0;
        self.count += 1;
    }

    fn finish(&mut self) {
        self.count = self.count.min(MOST_PARAMETERS);
    }

    fn clear(&mut self) {
        self.values[0] = 0;
        self.are_said = 0;
        self.are_joined_to_the_last = 0;
        self.count = 0;
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sequence {
    pub private: Option<u8>,
    pub parameters: Parameters,
    pub last: u8,
    intermediates: [u8; MOST_INTERMEDIATES],
    intermediate_count: usize,
}

impl Sequence {
    pub fn intermediates(&self) -> &[u8] {
        &self.intermediates[..self.intermediate_count]
    }

    pub fn is(&self, last: u8) -> bool {
        self.last == last && self.private.is_none() && self.intermediate_count == 0
    }

    fn intermediate(&mut self, byte: u8) -> bool {
        let Some(place) = self.intermediates.get_mut(self.intermediate_count) else {
            return false;
        };

        *place = byte;
        self.intermediate_count += 1;
        true
    }

    fn clear(&mut self) {
        self.private = None;
        self.parameters.clear();
        self.last = 0;
        self.intermediates = [0; MOST_INTERMEDIATES];
        self.intermediate_count = 0;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Ground,
    Escape,
    Header(Headed),
    Ignored(Headed),
    Text(Texted),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Headed {
    Control,
    Device,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Texted {
    System,
    Application,
    Device,
    PassedOver,
}

#[derive(Debug, Default)]
pub struct Parser {
    state: State,
    sequence: Sequence,
    string: Vec<u8>,
    is_too_long: bool,
    half_a_letter: [u8; LONGEST_LETTER],
    half_length: usize,
    skims_after: usize,
    skimmed_in_vain: u32,
}

impl Parser {
    pub fn read(&mut self, bytes: &[u8], actor: &mut impl Actor) -> usize {
        let mut read = 0;

        while read < bytes.len() && !actor.wants_a_pause() {
            let rest = &bytes[read..];
            let taken = match self.state {
                State::Ground => self.ground(rest, actor),
                State::Text(kind) => self.string(kind, rest, actor),
                State::Escape => self.escape(rest[0], actor),
                State::Header(kind) => self.header(kind, rest[0], actor),
                State::Ignored(kind) => self.ignored(kind, rest[0], actor),
            };

            self.skims_after = self.skims_after.saturating_sub(taken);
            read += taken;
        }

        read
    }

    fn rest_after(&mut self, skimmed: &Skimmed, read: usize) {
        if skimmed.taken > 0 {
            self.skimmed_in_vain = 0;
            self.skims_after = read + skimmed.looked_at;
        } else {
            let rests = skimmed.looked_at.max(BETWEEN_SKIMS) << self.skimmed_in_vain;

            self.skimmed_in_vain = (self.skimmed_in_vain + 1).min(LONGEST_REST);
            self.skims_after = read + rests;
        }
    }

    fn ground(&mut self, bytes: &[u8], actor: &mut impl Actor) -> usize {
        if self.half_length > 0 {
            return self.rest_of_a_letter(bytes[0], actor);
        }

        let mut read = 0;

        loop {
            let rest = &bytes[read..];
            let mut end = length_of_plain_text(rest);

            if rest.get(end).is_some_and(|byte| !byte.is_ascii()) {
                end += length_before_a_control(&rest[end..]);
                self.text(&rest[..end], end == rest.len(), actor);
            } else if end > 0 {
                actor.plain_text(&rest[..end]);
            }

            match rest.get(end) {
                None => return bytes.len(),

                Some(&ESCAPE) => {
                    read += end + self.escape_at(&rest[end..], actor);

                    if self.state != State::Ground || actor.wants_a_pause() {
                        return read;
                    }

                    continue;
                }

                Some(control) => self.control(*control, actor),
            }

            read += end + 1;

            if rest[end] == b'\n' && read >= self.skims_after {
                let skimmed = actor.skim_whole_lines(&bytes[read..]);

                self.rest_after(&skimmed, read);
                read += skimmed.taken;
            }
        }
    }

    fn escape_at(&mut self, bytes: &[u8], actor: &mut impl Actor) -> usize {
        self.begin_escape();

        if bytes.get(1) != Some(&b'[') {
            return 1;
        }

        self.state = State::Header(Headed::Control);

        let mut read = 2;

        if let Some(private @ b'<'..=b'?') = bytes.get(read) {
            self.sequence.private = Some(*private);
            read += 1;
        }

        read += self.sequence.parameters.read(&bytes[read..]);

        if let Some(last @ b'@'..=b'~') = bytes.get(read) {
            self.finish_header(Headed::Control, *last, actor);
            read += 1;
        }

        read
    }

    fn text(&mut self, mut bytes: &[u8], is_all_there_is: bool, actor: &mut impl Actor) {
        while !bytes.is_empty() {
            let error = match as_letters(bytes) {
                Ok(run) => return actor.text(run),
                Err(error) => error,
            };

            let (sound, rest) = bytes.split_at(error.valid_up_to());

            if let Ok(run) = str::from_utf8(sound)
                && !run.is_empty()
            {
                actor.text(run);
            }

            match error.error_len() {
                Some(broken) => {
                    actor.text(NOT_A_LETTER);
                    bytes = &rest[broken..];
                }

                None if is_all_there_is => {
                    self.half_a_letter[..rest.len()].copy_from_slice(rest);
                    self.half_length = rest.len();
                    return;
                }

                None => return actor.text(NOT_A_LETTER),
            }
        }
    }

    fn rest_of_a_letter(&mut self, byte: u8, actor: &mut impl Actor) -> usize {
        self.half_a_letter[self.half_length] = byte;

        let letters = self.half_a_letter;
        let held = &letters[..=self.half_length];

        match str::from_utf8(held) {
            Ok(letter) => {
                self.half_length = 0;
                actor.text(letter);
                1
            }

            Err(error) if error.error_len().is_none() => {
                self.half_length += 1;
                1
            }

            Err(_) => {
                self.half_length = 0;
                actor.text(NOT_A_LETTER);
                0
            }
        }
    }

    fn control(&mut self, byte: u8, actor: &mut impl Actor) {
        match byte {
            ESCAPE => self.begin_escape(),
            CANCEL | SUBSTITUTE => self.state = State::Ground,
            DELETE => {}
            control => actor.control(control),
        }
    }

    fn begin_escape(&mut self) {
        self.sequence.clear();
        self.state = State::Escape;
    }

    fn escape(&mut self, byte: u8, actor: &mut impl Actor) -> usize {
        match byte {
            _ if is_control(byte) => self.control(byte, actor),

            b' '..=b'/' => {
                self.sequence.intermediate(byte);
            }

            _ if self.sequence.intermediate_count > 0 => {
                self.state = State::Ground;
                actor.escape(self.sequence.intermediates(), byte);
            }

            b'[' => self.state = State::Header(Headed::Control),
            b'P' => self.state = State::Header(Headed::Device),
            b']' => self.begin_string(Texted::System),
            b'_' => self.begin_string(Texted::Application),
            b'X' | b'^' => self.begin_string(Texted::PassedOver),

            _ => {
                self.state = State::Ground;

                if byte.is_ascii() {
                    actor.escape(&[], byte);
                }
            }
        }

        1
    }

    fn header(&mut self, kind: Headed, byte: u8, actor: &mut impl Actor) -> usize {
        let is_first = self.sequence.parameters.is_empty()
            && self.sequence.private.is_none()
            && self.sequence.intermediate_count == 0;
        let comes_before_intermediates = self.sequence.intermediate_count == 0;

        match byte {
            _ if is_control(byte) => self.control_within(kind, byte, actor),
            b'0'..=b'9' if comes_before_intermediates => self.sequence.parameters.digit(byte),

            b':' | b';' if comes_before_intermediates => {
                self.sequence.parameters.separate(byte == b':');
            }

            b'<'..=b'?' if is_first => self.sequence.private = Some(byte),

            b' '..=b'/' => {
                if !self.sequence.intermediate(byte) {
                    self.state = State::Ignored(kind);
                }
            }

            b'@'..=b'~' => self.finish_header(kind, byte, actor),
            _ => self.state = State::Ignored(kind),
        }

        1
    }

    fn finish_header(&mut self, kind: Headed, last: u8, actor: &mut impl Actor) {
        self.sequence.last = last;
        self.sequence.parameters.finish();

        match kind {
            Headed::Control => {
                self.state = State::Ground;
                actor.control_sequence(&self.sequence);
            }

            Headed::Device => self.begin_string(Texted::Device),
        }
    }

    fn ignored(&mut self, kind: Headed, byte: u8, actor: &mut impl Actor) -> usize {
        match byte {
            _ if is_control(byte) => self.control_within(kind, byte, actor),

            b'@'..=b'~' => match kind {
                Headed::Control => self.state = State::Ground,
                Headed::Device => self.begin_string(Texted::PassedOver),
            },

            _ => {}
        }

        1
    }

    fn control_within(&mut self, kind: Headed, byte: u8, actor: &mut impl Actor) {
        let is_run = kind == Headed::Control || matches!(byte, ESCAPE | CANCEL | SUBSTITUTE);

        if is_run {
            self.control(byte, actor);
        }
    }

    fn begin_string(&mut self, kind: Texted) {
        self.string.clear();
        self.string.shrink_to(KEPT_BETWEEN_STRINGS);
        self.is_too_long = false;
        self.state = State::Text(kind);
    }

    fn string(&mut self, kind: Texted, bytes: &[u8], actor: &mut impl Actor) -> usize {
        let ends_by_bell = kind == Texted::System;
        let end = bytes.iter().position(|byte| {
            matches!(*byte, ESCAPE | CANCEL | SUBSTITUTE) || ends_by_bell && *byte == BELL
        });

        self.keep(kind, &bytes[..end.unwrap_or(bytes.len())]);

        let Some(end) = end else {
            return bytes.len();
        };

        match bytes[end] {
            CANCEL | SUBSTITUTE => self.state = State::Ground,

            BELL => {
                self.state = State::Ground;
                self.hand_over(kind, true, actor);
            }

            _ => {
                self.hand_over(kind, false, actor);
                self.begin_escape();
            }
        }

        end + 1
    }

    fn keep(&mut self, kind: Texted, bytes: &[u8]) {
        let most = match kind {
            Texted::PassedOver => return,
            Texted::System => LONGEST_COMMAND,
            Texted::Application | Texted::Device => LONGEST_PICTURE,
        };

        if self.is_too_long || self.string.len() + bytes.len() > most {
            self.is_too_long = true;
            self.string.clear();
            return;
        }

        self.string.extend_from_slice(bytes);
    }

    fn hand_over(&mut self, kind: Texted, ended_by_bell: bool, actor: &mut impl Actor) {
        if self.is_too_long {
            return;
        }

        match kind {
            Texted::System => actor.system_command(&self.string, ended_by_bell),
            Texted::Application => actor.application_command(&self.string),
            Texted::Device => actor.device_string(&self.sequence, &self.string),
            Texted::PassedOver => {}
        }
    }
}

fn is_control(byte: u8) -> bool {
    byte < b' ' || byte == DELETE
}

pub(crate) fn as_letters(bytes: &[u8]) -> Result<&str, Utf8Error> {
    const WORTH_MANY_AT_ONCE: usize = 64;

    if bytes.len() >= WORTH_MANY_AT_ONCE
        && let Ok(letters) = simdutf8::basic::from_utf8(bytes)
    {
        return Ok(letters);
    }

    str::from_utf8(bytes)
}

pub(crate) fn length_of_plain_text(bytes: &[u8]) -> usize {
    length_before(bytes, HIGHEST_BITS, |byte| {
        is_control(byte) || !byte.is_ascii()
    })
}

pub(crate) fn length_before_a_control(bytes: &[u8]) -> usize {
    length_before(bytes, 0, is_control)
}

fn length_before(bytes: &[u8], also: u64, ends: impl Fn(u8) -> bool) -> usize {
    let (words, rest) = bytes.as_chunks::<8>();

    for (place, word) in words.iter().enumerate() {
        let word = u64::from_le_bytes(*word);
        let differs = word ^ (IN_EACH_BYTE * u64::from(DELETE));

        let is_low = word.wrapping_sub(IN_EACH_BYTE * u64::from(b' ')) & !word;
        let is_delete = differs.wrapping_sub(IN_EACH_BYTE) & !differs;

        let controls = (is_low | is_delete) & HIGHEST_BITS | word & also;

        if controls != 0 {
            return place * 8 + controls.trailing_zeros() as usize / 8;
        }
    }

    let in_the_rest = rest
        .iter()
        .position(|byte| ends(*byte))
        .unwrap_or(rest.len());

    words.len() * 8 + in_the_rest
}

#[cfg(test)]
mod tests {
    use std::str;

    use super::{
        Actor, LONGEST_COMMAND, MOST_PARAMETERS, Parameters, Parser, Sequence, is_control,
        length_before_a_control,
    };

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Did {
        Text(String),
        Control(u8),
        Escape(Vec<u8>, u8),
        Sequence(Option<u8>, Vec<Vec<Option<u16>>>, Vec<u8>, u8),
        Device(u8, Vec<u8>),
        System(Vec<u8>, bool),
        Application(Vec<u8>),
    }

    #[derive(Default)]
    struct Recorder(Vec<Did>);

    impl Actor for Recorder {
        fn text(&mut self, run: &str) {
            if let Some(Did::Text(text)) = self.0.last_mut() {
                text.push_str(run);
            } else {
                self.0.push(Did::Text(run.to_owned()));
            }
        }

        fn plain_text(&mut self, run: &[u8]) {
            self.text(str::from_utf8(run).unwrap());
        }

        fn control(&mut self, control: u8) {
            self.0.push(Did::Control(control));
        }

        fn escape(&mut self, intermediates: &[u8], last: u8) {
            self.0.push(Did::Escape(intermediates.to_vec(), last));
        }

        fn control_sequence(&mut self, sequence: &Sequence) {
            self.0.push(Did::Sequence(
                sequence.private,
                groups_of(&sequence.parameters),
                sequence.intermediates().to_vec(),
                sequence.last,
            ));
        }

        fn device_string(&mut self, sequence: &Sequence, data: &[u8]) {
            self.0.push(Did::Device(sequence.last, data.to_vec()));
        }

        fn system_command(&mut self, command: &[u8], ended_by_bell: bool) {
            self.0.push(Did::System(command.to_vec(), ended_by_bell));
        }

        fn application_command(&mut self, command: &[u8]) {
            self.0.push(Did::Application(command.to_vec()));
        }
    }

    fn done_by<'a>(pieces: impl IntoIterator<Item = &'a [u8]>) -> Vec<Did> {
        let mut parser = Parser::default();
        let mut recorder = Recorder::default();

        for piece in pieces {
            assert_eq!(parser.read(piece, &mut recorder), piece.len());
        }

        recorder.0
    }

    fn done(bytes: &[u8]) -> Vec<Did> {
        done_by([bytes])
    }

    fn groups_of(parameters: &Parameters) -> Vec<Vec<Option<u16>>> {
        let mut groups = Vec::new();
        let mut place = 0;

        while place < parameters.len() {
            let next = parameters.group_after(place);

            groups.push((place..next).map(|place| parameters.said(place)).collect());
            place = next;
        }

        groups
    }

    fn sequence(groups: &[&[Option<u16>]], last: u8) -> Did {
        Did::Sequence(
            None,
            groups.iter().map(|group| group.to_vec()).collect(),
            Vec::new(),
            last,
        )
    }

    #[test]
    fn input_split_anywhere_does_what_it_does_whole() {
        let input = "a漢🚀\r\n\x1b[1;38:2::1:2:3m\x1b(0\x1b]2;tïtle\x07\x1b]8;;x\x1b\\\x1bPq#1\x1b\\\x1b_Ga=q;AA==\x1b\\\x1b[?25$pé\x1b7"
            .as_bytes();
        let whole = done(input);

        assert_eq!(done_by(input.chunks(1)), whole);

        for place in 0..input.len() {
            let (before, after) = input.split_at(place);

            assert_eq!(done_by([before, after]), whole, "split at {place}");
        }
    }

    #[test]
    fn a_control_is_found_wherever_it_stands_beside_any_byte() {
        for control in (0..=u8::MAX).filter(|byte| is_control(*byte)) {
            for beside in (0..=u8::MAX).filter(|byte| !is_control(*byte)) {
                for place in 0..20 {
                    let mut bytes = [beside; 20];

                    bytes[place] = control;

                    assert_eq!(length_before_a_control(&bytes), place);
                    assert_eq!(length_before_a_control(&bytes[..place]), place);
                }
            }
        }
    }

    #[test]
    fn a_control_sequence_is_read_with_its_groups() {
        assert_eq!(
            done(b"\x1b[;4:3;;58:2::9mx"),
            [
                sequence(
                    &[
                        &[None],
                        &[Some(4), Some(3)],
                        &[None],
                        &[Some(58), Some(2), None, Some(9)],
                    ],
                    b'm'
                ),
                Did::Text("x".to_owned()),
            ]
        );
        assert_eq!(
            done(b"\x1b[?2026$p"),
            [Did::Sequence(
                Some(b'?'),
                vec![vec![Some(2026)]],
                b"$".to_vec(),
                b'p'
            )]
        );
    }

    #[test]
    fn more_parameters_than_are_kept_and_larger_ones_do_no_harm() {
        let many = format!("\x1b[{}7m", "1;".repeat(100));
        let done = done(many.as_bytes());

        let [Did::Sequence(_, groups, _, b'm')] = done.as_slice() else {
            panic!("{done:?}");
        };

        assert_eq!(groups.len(), MOST_PARAMETERS);
        assert_eq!(
            super::tests::done(b"\x1b[99999999A"),
            [sequence(&[&[Some(u16::MAX)]], b'A')]
        );
    }

    #[test]
    fn a_control_within_a_sequence_runs_and_the_sequence_goes_on() {
        assert_eq!(
            done(b"\x1b[3\n1A"),
            [Did::Control(b'\n'), sequence(&[&[Some(31)]], b'A')]
        );
    }

    #[test]
    fn a_sequence_cut_off_or_malformed_leaves_the_text_after_it() {
        let text = [Did::Text("x".to_owned())];

        for input in [
            "\x1b[31\x18x",
            "\x1b[3?1mx",
            "\x1b]0;never\x18x",
            "\x1bP1$1qab\x1bZx",
            "\x1b[1$2mx",
        ] {
            let done = done(input.as_bytes());

            assert_eq!(done.last(), text.last(), "{input:?}: {done:?}");
            assert!(!done.iter().any(|did| matches!(did, Did::Sequence(..))));
        }
    }

    #[test]
    fn bytes_that_are_no_letters_are_shown_as_such() {
        let shown = |bytes: &[u8]| match done(bytes).as_slice() {
            [Did::Text(text)] => text.clone(),
            other => panic!("{other:?}"),
        };

        assert_eq!(shown(b"a\xffb"), "a\u{fffd}b");
        assert_eq!(shown(b"\xe6\xbcx"), "\u{fffd}x");
        assert_eq!(shown(b"\xf0\x9f\x9a\xe6\xbc\xa2"), "\u{fffd}漢");
        assert_eq!(
            done(b"\xe6\xbc\n"),
            [Did::Text("\u{fffd}".to_owned()), Did::Control(b'\n')]
        );
    }

    #[test]
    fn half_a_letter_cut_off_by_a_control_in_the_next_piece_is_shown_as_none() {
        assert_eq!(
            done_by([b"\xe6\xbc".as_slice(), b"\n"]),
            [Did::Text("\u{fffd}".to_owned()), Did::Control(b'\n')]
        );
    }

    #[test]
    fn a_string_too_long_is_dropped_whole() {
        let mut input = b"\x1b]0;".to_vec();

        input.resize(LONGEST_COMMAND + 10, b'a');
        input.extend_from_slice(b"\x07x");

        assert_eq!(done(&input), [Did::Text("x".to_owned())]);
    }

    #[test]
    fn a_string_is_ended_as_it_may_be() {
        assert_eq!(done(b"\x1b]0;a\x07"), [Did::System(b"0;a".to_vec(), true)]);
        assert_eq!(
            done(b"\x1b]0;a\x1b\\"),
            [
                Did::System(b"0;a".to_vec(), false),
                Did::Escape(Vec::new(), b'\\')
            ]
        );
        assert_eq!(
            done(b"\x1b_Ga\x07b\x1b\\"),
            [
                Did::Application(b"Ga\x07b".to_vec()),
                Did::Escape(Vec::new(), b'\\')
            ]
        );
        assert_eq!(
            done(b"\x1b^private\x1b\\"),
            [Did::Escape(Vec::new(), b'\\')]
        );
    }
}
