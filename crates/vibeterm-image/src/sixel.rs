use vibeterm_core::PixelSize;

use crate::{Error, Picture, Result};

const BAND: usize = 6;
pub const LONGEST_SIDE: usize = 10_000;
pub const MOST_PIXELS: usize = 64 << 20;
pub const COLOURS: usize = 1024;
const MOST_NUMBERS: usize = 5;
const CLEAR: [u8; 4] = [0; 4];
const FIRST_COLOURS: [[u8; 3]; 16] = [
    [0, 0, 0],
    [51, 51, 204],
    [204, 36, 36],
    [51, 204, 51],
    [204, 51, 204],
    [51, 204, 204],
    [204, 204, 51],
    [135, 135, 135],
    [66, 66, 66],
    [84, 84, 153],
    [153, 66, 66],
    [84, 153, 84],
    [153, 84, 153],
    [84, 153, 153],
    [153, 153, 84],
    [204, 204, 204],
];

struct Canvas {
    rows: Vec<Vec<[u8; 4]>>,
    colours: Vec<[u8; 4]>,
    chosen: [u8; 4],
    column: usize,
    top: usize,
    width: usize,
    held: usize,
    said: (usize, usize),
}

impl Canvas {
    fn new() -> Self {
        let mut colours = vec![[0, 0, 0, u8::MAX]; COLOURS];

        for (place, [red, green, blue]) in colours.iter_mut().zip(FIRST_COLOURS) {
            *place = [red, green, blue, u8::MAX];
        }

        Self {
            rows: Vec::new(),
            chosen: colours[0],
            colours,
            column: 0,
            top: 0,
            width: 0,
            held: 0,
            said: (0, 0),
        }
    }

    fn put(&mut self, bits: u8, times: usize) -> Result<()> {
        let end = (self.column + times).min(LONGEST_SIDE);

        for down in (0..BAND).filter(|down| bits >> down & 1 == 1) {
            let place = self.top + down;

            if place >= LONGEST_SIDE {
                break;
            }

            if self.rows.len() <= place {
                self.rows.resize_with(place + 1, Vec::new);
            }

            let row = &mut self.rows[place];

            if row.len() < end {
                self.held += end - row.len();
                row.resize(end, CLEAR);
            }

            row[self.column.min(end)..end].fill(self.chosen);
        }

        if self.held > MOST_PIXELS {
            return Err(Error::TooLarge {
                most: MOST_PIXELS * CLEAR.len(),
            });
        }

        self.column = end;
        self.width = self.width.max(end);
        Ok(())
    }

    fn choose(&mut self, numbers: &[u32]) {
        let place = numbers.first().map_or(0, |place| *place as usize) % COLOURS;

        if let [_, space, one, two, three] = *numbers {
            let share = |part: u32| (part.min(100) * 255 / 100) as u8;

            self.colours[place] = match space {
                1 => by_hue(one, two, three),
                _ => [share(one), share(two), share(three), u8::MAX],
            };
        }

        self.chosen = self.colours[place];
    }

    fn whole(self) -> Result<Picture> {
        let width = self.width.max(self.said.0.min(LONGEST_SIDE));
        let height = self.rows.len().max(self.said.1.min(LONGEST_SIDE));

        if width.saturating_mul(height) > MOST_PIXELS {
            return Err(Error::TooLarge {
                most: MOST_PIXELS * CLEAR.len(),
            });
        }

        let mut rgba = vec![0; width * height * CLEAR.len()];

        for (line, row) in rgba
            .chunks_exact_mut((width * CLEAR.len()).max(1))
            .zip(&self.rows)
        {
            line[..row.len() * CLEAR.len()].copy_from_slice(row.as_flattened());
        }

        Picture::from_rgba(
            PixelSize {
                width: width as u32,
                height: height as u32,
            },
            rgba,
        )
    }
}

pub fn decoded(data: &[u8]) -> Result<Picture> {
    let mut canvas = Canvas::new();
    let mut left = data;
    let mut times = 1;

    while let Some((byte, rest)) = left.split_first() {
        left = rest;

        match byte {
            b'?'..=b'~' => {
                canvas.put(byte - b'?', times)?;
                times = 1;
            }

            b'!' => times = (numbers(&mut left)[0] as usize).clamp(1, LONGEST_SIDE),
            b'#' => canvas.choose(&numbers(&mut left)),
            b'$' => canvas.column = 0,

            b'-' => {
                canvas.column = 0;
                canvas.top += BAND;
            }

            b'"' => {
                if let [_, _, width, height, ..] = *numbers(&mut left) {
                    canvas.said = (width as usize, height as usize);
                }
            }

            _ => {}
        }
    }

    canvas.whole()
}

fn numbers(left: &mut &[u8]) -> Vec<u32> {
    let mut numbers = vec![0_u32];

    while let Some((byte, rest)) = left.split_first() {
        match byte {
            b'0'..=b'9' => {
                if let Some(last) = numbers.last_mut() {
                    *last = last
                        .saturating_mul(10)
                        .saturating_add(u32::from(byte - b'0'));
                }
            }

            b';' if numbers.len() < MOST_NUMBERS => numbers.push(0),
            b';' => {}
            _ => break,
        }

        *left = rest;
    }

    numbers
}

fn by_hue(hue: u32, light: u32, full: u32) -> [u8; 4] {
    const BLUE_IS_FIRST: u32 = 240;

    let hue = ((hue % 360 + BLUE_IS_FIRST) % 360) as f32 / 60.0;
    let light = light.min(100) as f32 / 100.0;
    let full = full.min(100) as f32 / 100.0;

    let chroma = (1.0 - (2.0 * light - 1.0).abs()) * full;
    let between = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
    let least = light - chroma / 2.0;

    let (red, green, blue) = match hue as u32 {
        0 => (chroma, between, 0.0),
        1 => (between, chroma, 0.0),
        2 => (0.0, chroma, between),
        3 => (0.0, between, chroma),
        4 => (between, 0.0, chroma),
        _ => (chroma, 0.0, between),
    };
    let share = |part: f32| ((part + least) * 255.0).round() as u8;

    [share(red), share(green), share(blue), u8::MAX]
}

#[cfg(test)]
mod tests {
    use super::decoded;

    fn pixel(data: &str, x: usize, y: usize) -> [u8; 4] {
        let picture = decoded(data.as_bytes()).unwrap();
        let start = (y * picture.size().width as usize + x) * 4;

        picture.rgba()[start..start + 4].try_into().unwrap()
    }

    #[test]
    fn bands_repeats_and_colours_land_where_they_are_said() {
        let data = "\"1;1;4;12#1;2;100;0;0#2;2;0;100;0#1!4~$-#2??~~";
        let picture = decoded(data.as_bytes()).unwrap();

        assert_eq!((picture.size().width, picture.size().height), (4, 12));
        assert_eq!(pixel(data, 3, 5), [255, 0, 0, 255]);
        assert_eq!(pixel(data, 0, 6), [0, 0, 0, 0]);
        assert_eq!(pixel(data, 2, 11), [0, 255, 0, 255]);
    }

    #[test]
    fn a_hue_is_counted_from_blue() {
        assert_eq!(pixel("#1;1;0;50;100#1@", 0, 0), [0, 0, 255, 255]);
        assert_eq!(pixel("#1;1;120;50;100#1@", 0, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn a_later_colour_is_laid_over_the_one_before_it() {
        let data = "#1;2;100;100;100~~$#2;2;0;0;0?@";

        assert_eq!(pixel(data, 0, 0), [255; 4]);
        assert_eq!(pixel(data, 1, 0), [0, 0, 0, 255]);
        assert_eq!(pixel(data, 1, 1), [255; 4]);
    }

    #[test]
    fn what_is_no_picture_or_too_large_a_one_is_refused() {
        assert!(decoded(b"").is_err());
        assert!(decoded(b"\"1;1;4294967295;4294967295").is_err());
        assert!(decoded(b"!99999999999~").is_ok());

        let tall = "!10000~-".repeat(1700);

        assert!(decoded(tall.as_bytes()).is_err());
    }
}
