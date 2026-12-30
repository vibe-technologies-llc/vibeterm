#![no_main]

use libfuzzer_sys::fuzz_target;
use vibeterm_image::{
    Job, base64,
    kitty::{Command, Format, Medium},
};

const FORMATS: [Format; 5] = [
    Format::Rgb,
    Format::Rgba,
    Format::Png,
    Format::Sixel,
    Format::AsItBegins,
];
const COMPRESSED: u8 = 1 << 3;
const RGBA_BYTES: usize = 4;

fuzz_target!(|data: &[u8]| {
    let [kind, width, height, sent @ ..] = data else {
        return;
    };

    let format = FORMATS[usize::from(kind & (COMPRESSED - 1)) % FORMATS.len()];
    let is_compressed = kind & COMPRESSED != 0;

    let (medium, payload) = if is_compressed {
        (Medium::Direct, base64::encoded(sent).into_bytes())
    } else {
        (Medium::Raw, sent.to_vec())
    };

    let job = Job {
        command: Command {
            format,
            medium,
            is_compressed,
            width: u32::from(*width),
            height: u32::from(*height),
            payload,
            ..Command::default()
        },
    };

    if let Ok(picture) = job.done().picture {
        let size = picture.size();

        assert_eq!(
            picture.rgba().len(),
            size.width as usize * size.height as usize * RGBA_BYTES
        );
    }
});
