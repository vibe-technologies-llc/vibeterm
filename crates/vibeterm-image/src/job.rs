use std::{
    env,
    ffi::OsStr,
    fs::{self, File, Metadata},
    io::{Cursor, Read, Seek, SeekFrom},
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    time::Duration,
};

use flate2::read::ZlibDecoder;
use rustix::fs::{Mode, OFlags};
use vibeterm_core::PixelSize;
use zune_jpeg::{
    JpegDecoder,
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
};

use crate::{
    Error, Picture, Result, base64,
    kitty::{Command, Format, Medium},
    picture::of_possible_sides,
    sixel,
};

const MOST_BYTES: usize = 400 << 20;
const SHARED_MEMORY: &str = "/dev/shm";
const NAMED_FOR_THE_PROTOCOL: &str = "tty-graphics-protocol";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub command: Command,
}

#[derive(Debug)]
pub struct Done {
    pub command: Command,
    pub picture: Result<Picture>,
}

impl Job {
    pub fn names_a_file(&self) -> bool {
        matches!(
            self.command.medium,
            Medium::File | Medium::TemporaryFile | Medium::SharedMemory
        )
    }

    pub fn refused_from_elsewhere(self) -> Done {
        Done {
            picture: Err(Error::NamedFromElsewhere),
            command: Command {
                payload: Vec::new(),
                ..self.command
            },
        }
    }

    pub fn done(self) -> Done {
        let picture = decoded(&self.command);

        Done {
            picture,
            command: Command {
                payload: Vec::new(),
                ..self.command
            },
        }
    }
}

struct Opened {
    file: File,
    said: Metadata,
    bytes: Vec<u8>,
}

fn decoded(command: &Command) -> Result<Picture> {
    if command.medium == Medium::Raw {
        return of_format(&command.payload, command);
    }

    let sent = base64::decoded(&command.payload)?;

    let (bytes, shared) = match command.medium {
        Medium::Direct | Medium::Raw => (sent, None),
        Medium::File => (read_from(&path_of(&sent)?, command)?.bytes, None),

        Medium::TemporaryFile => {
            let path = path_of(&sent)?;
            let opened = read_from(&path, command)?;

            if let Some(target) = removable_temporary(&path, &opened.said) {
                let _ = fs::remove_file(target);
            }

            (opened.bytes, None)
        }

        Medium::SharedMemory => {
            let path = shared_memory(&sent)?;
            let opened = read_from(&path, command)?;

            (opened.bytes, Some((path, opened.file, opened.said)))
        }
    };

    let (unpacked, compressed_used) = if command.is_compressed {
        let mut decoder = ZlibDecoder::new(bytes.as_slice());

        let unpacked = read_at_most(&mut decoder, |source| Error::NotCompressed { source })?;

        (unpacked, Some(decoder.total_in()))
    } else {
        (Vec::new(), None)
    };

    let pixels = if command.is_compressed {
        unpacked.as_slice()
    } else {
        bytes.as_slice()
    };
    let picture = of_format(pixels, command)?;

    if let Some((path, mut file, said)) = shared
        && was_just_written(&said)
        && holds_only_a_picture(&mut file, &bytes, pixels, compressed_used, command)
        && let Some(target) = removable_shared(&path, &said)
    {
        let _ = fs::remove_file(target);
    }

    Ok(picture)
}

fn of_format(bytes: &[u8], command: &Command) -> Result<Picture> {
    let size = PixelSize {
        width: command.width,
        height: command.height,
    };

    match command.format {
        Format::Png => png(bytes),
        Format::Sixel => sixel::decoded(bytes),
        Format::AsItBegins => as_it_begins(bytes),
        Format::Rgb => Picture::from_rgb(size, whole_picture(bytes, size, 3)),
        Format::Rgba => Picture::from_rgba(size, whole_picture(bytes, size, 4).to_vec()),
    }
}

fn as_it_begins(bytes: &[u8]) -> Result<Picture> {
    const PNG: &[u8] = b"\x89PNG";
    const JPEG: &[u8] = b"\xff\xd8\xff";

    if bytes.starts_with(PNG) {
        png(bytes)
    } else if bytes.starts_with(JPEG) {
        jpeg(bytes)
    } else {
        Err(Error::OfAnotherFormat)
    }
}

fn jpeg(bytes: &[u8]) -> Result<Picture> {
    let not_jpeg = |source| Error::NotJpeg {
        source: Box::new(source),
    };

    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);

    decoder.decode_headers().map_err(not_jpeg)?;

    let (width, height) = decoder.dimensions().ok_or(Error::OfAnotherFormat)?;

    let size = PixelSize {
        width: width as u32,
        height: height as u32,
    };

    of_possible_sides(size)?;

    let pixels = decoder.decode().map_err(not_jpeg)?;

    Picture::from_rgba(size, pixels)
}

fn whole_picture(bytes: &[u8], size: PixelSize, bytes_a_pixel: usize) -> &[u8] {
    let expected = (size.width as usize)
        .saturating_mul(size.height as usize)
        .saturating_mul(bytes_a_pixel);

    bytes.get(..expected).unwrap_or(bytes)
}

fn png(bytes: &[u8]) -> Result<Picture> {
    let not_png = |source| Error::NotPng {
        source: Box::new(source),
    };

    let limits = png::Limits { bytes: MOST_BYTES };
    let mut decoder = png::Decoder::new_with_limits(Cursor::new(bytes), limits);

    decoder.set_transformations(png::Transformations::normalize_to_color8());

    let mut reader = decoder.read_info().map_err(not_png)?;

    let size = PixelSize {
        width: reader.info().width,
        height: reader.info().height,
    };

    of_possible_sides(size)?;

    let length = reader
        .output_buffer_size()
        .filter(|length| *length <= MOST_BYTES)
        .ok_or(Error::TooLarge { most: MOST_BYTES })?;
    let mut pixels = vec![0; length];

    let frame = reader.next_frame(&mut pixels).map_err(not_png)?;

    pixels.truncate(frame.buffer_size());

    match frame.color_type {
        png::ColorType::Rgba => Picture::from_rgba(size, pixels),
        png::ColorType::Rgb | png::ColorType::Indexed => Picture::from_rgb(size, &pixels),

        png::ColorType::Grayscale => Picture::from_rgba(
            size,
            pixels
                .iter()
                .flat_map(|grey| [*grey, *grey, *grey, u8::MAX])
                .collect(),
        ),

        png::ColorType::GrayscaleAlpha => Picture::from_rgba(
            size,
            pixels
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|pixel| [pixel[0], pixel[0], pixel[0], pixel[1]])
                .collect(),
        ),
    }
}

fn path_of(sent: &[u8]) -> Result<PathBuf> {
    let path = PathBuf::from(OsStr::from_bytes(sent));

    if sent.contains(&0) || !path.is_absolute() {
        return Err(Error::NotAPath);
    }

    Ok(path)
}

fn shared_memory(sent: &[u8]) -> Result<PathBuf> {
    let name = sent.strip_prefix(b"/").unwrap_or(sent);
    let is_a_name = !name.is_empty() && !name.contains(&b'/') && !name.contains(&0);

    if !is_a_name || matches!(name, b"." | b"..") {
        return Err(Error::NotAPath);
    }

    Ok(Path::new(SHARED_MEMORY).join(OsStr::from_bytes(name)))
}

fn same_regular_file(path: &Path, opened: &Metadata) -> bool {
    fs::symlink_metadata(path).is_ok_and(|entry| {
        entry.file_type().is_file() && entry.dev() == opened.dev() && entry.ino() == opened.ino()
    })
}

fn removable_temporary(path: &Path, opened: &Metadata) -> Option<PathBuf> {
    let name = path.file_name()?;

    if !name.to_string_lossy().contains(NAMED_FOR_THE_PROTOCOL) {
        return None;
    }

    let parent = path.parent()?.canonicalize().ok()?;
    let in_temporary_folder = [
        PathBuf::from("/tmp"),
        PathBuf::from(SHARED_MEMORY),
        env::temp_dir(),
    ]
    .into_iter()
    .filter_map(|folder| folder.canonicalize().ok())
    .any(|folder| parent.starts_with(folder));

    if !in_temporary_folder {
        return None;
    }

    let target = parent.join(name);

    same_regular_file(&target, opened).then_some(target)
}

fn removable_shared(path: &Path, opened: &Metadata) -> Option<PathBuf> {
    let name = path.file_name()?;
    let parent = path.parent()?.canonicalize().ok()?;

    let target = parent.join(name);

    same_regular_file(&target, opened).then_some(target)
}

fn was_just_written(said: &Metadata) -> bool {
    const LATELY: Duration = Duration::from_secs(60);

    said.modified()
        .is_ok_and(|written| written.elapsed().is_ok_and(|since| since < LATELY))
}

fn png_length(bytes: &[u8]) -> Option<usize> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

    if !bytes.starts_with(SIGNATURE) {
        return None;
    }

    let mut at = SIGNATURE.len();

    while at < bytes.len() {
        let header = bytes.get(at..at.checked_add(8)?)?;
        let length = usize::try_from(u32::from_be_bytes(header[..4].try_into().ok()?)).ok()?;
        let kind = &header[4..8];
        let next = at.checked_add(12)?.checked_add(length)?;

        if next > bytes.len() {
            return None;
        }

        at = next;

        if kind == b"IEND" {
            return Some(at);
        }
    }

    None
}

fn picture_length(bytes: &[u8], command: &Command) -> Option<usize> {
    let raw_length = |bytes_a_pixel: u64| {
        u64::from(command.width)
            .checked_mul(u64::from(command.height))?
            .checked_mul(bytes_a_pixel)
            .and_then(|total| usize::try_from(total).ok())
    };

    match command.format {
        Format::Rgb => raw_length(3),
        Format::Rgba => raw_length(4),
        Format::Png => png_length(bytes),
        Format::AsItBegins | Format::Sixel => None,
    }
}

fn holds_only_a_picture(
    file: &mut File,
    raw: &[u8],
    pixels: &[u8],
    compressed_used: Option<u64>,
    command: &Command,
) -> bool {
    const A_PAGE: u64 = 1 << 16;

    let start = u64::from(command.start);

    if start > A_PAGE {
        return false;
    }

    let Some(picture_end) = picture_length(pixels, command) else {
        return false;
    };

    let used = match compressed_used {
        Some(used) => {
            if pixels.len() > picture_end {
                return false;
            }

            let Ok(used) = usize::try_from(used) else {
                return false;
            };

            used
        }

        None => picture_end,
    };

    let Some(trailing_read) = raw.get(used..) else {
        return false;
    };

    let already = trailing_read.len() as u64;

    if already > A_PAGE || trailing_read.iter().any(|byte| *byte != 0) {
        return false;
    }

    if command.length > 0 {
        let limit = A_PAGE - already + 1;
        let mut rest = Vec::new();

        if file.by_ref().take(limit).read_to_end(&mut rest).is_err() {
            return false;
        }

        if already + rest.len() as u64 > A_PAGE || rest.iter().any(|byte| *byte != 0) {
            return false;
        }
    }

    if start > 0 {
        let mut before = vec![0; start as usize];

        if file.seek(SeekFrom::Start(0)).is_err() || file.read_exact(&mut before).is_err() {
            return false;
        }

        if before.iter().any(|byte| *byte != 0) {
            return false;
        }
    }

    true
}

fn read_from(path: &Path, command: &Command) -> Result<Opened> {
    let unreadable = |source| Error::Unreadable { source };

    let never_waiting = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    let opened = rustix::fs::open(path, never_waiting, Mode::empty())
        .map_err(|error| unreadable(error.into()))?;
    let mut file = File::from(opened);

    let said = file.metadata().map_err(unreadable)?;

    if !said.is_file() {
        return Err(Error::NotARegularFile);
    }

    if command.start > 0 {
        file.seek(SeekFrom::Start(u64::from(command.start)))
            .map_err(unreadable)?;
    }

    let bytes = if command.length > 0 {
        read_at_most(file.by_ref().take(u64::from(command.length)), unreadable)?
    } else {
        read_at_most(file.by_ref(), unreadable)?
    };

    Ok(Opened { file, said, bytes })
}

fn read_at_most(from: impl Read, failed: impl Fn(std::io::Error) -> Error) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();

    from.take(MOST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;

    if bytes.len() > MOST_BYTES {
        return Err(Error::TooLarge { most: MOST_BYTES });
    }

    Ok(bytes)
}

#[cfg(test)]
mod tests {
    const A_JPEG: &str = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAMCAgMCAgMDAwMEAwMEBQgFBQQEBQoHBwYIDAoMDAsKCwsNDhIQDQ4RDgsLEBYQERMUFRUVDA8XGBYUGBIUFRT/2wBDAQMEBAUEBQkFBQkUDQsNFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBT/wAARCAAIAAgDASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAf/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFQEBAQAAAAAAAAAAAAAAAAAABwj/xAAUEQEAAAAAAAAAAAAAAAAAAAAA/9oADAMBAAIRAxEAPwCBADJcb//Z";

    use std::{
        env,
        fs::{self, Permissions},
        io::Write,
        os::unix::fs::{PermissionsExt, symlink},
        path::{Path, PathBuf},
        process,
    };

    use flate2::{Compression, write::ZlibEncoder};
    use rustix::fs::{CWD, FileType, Mode};
    use vibeterm_core::PixelSize;
    use zune_jpeg::{JpegDecoder, zune_core::bytestream::ZCursor};

    use super::{Job, MOST_BYTES};
    use crate::{
        Error, Picture, Result, base64,
        kitty::{Command, Format, Medium},
    };

    const RED_AND_CLEAR: [u8; 8] = [255, 0, 0, 255, 0, 0, 0, 0];

    fn as_png() -> Vec<u8> {
        let mut written = Vec::new();

        let mut encoder = png::Encoder::new(&mut written, 2, 1);

        encoder.set_color(png::ColorType::Rgba);

        let mut writer = encoder.write_header().unwrap();

        writer.write_image_data(&RED_AND_CLEAR).unwrap();
        writer.finish().unwrap();
        written
    }

    fn done(command: Command, sent: &[u8]) -> Result<Picture> {
        Job {
            command: Command {
                payload: base64::encoded(sent).into_bytes(),
                ..command
            },
        }
        .done()
        .picture
    }

    #[test]
    fn a_file_named_from_elsewhere_is_neither_read_nor_deleted() {
        let path = env::temp_dir().join(format!("tty-graphics-protocol-far-{}", process::id()));

        fs::write(&path, as_png()).unwrap();

        for medium in [Medium::File, Medium::TemporaryFile, Medium::SharedMemory] {
            let job = Job {
                command: Command {
                    payload: base64::encoded(path.as_os_str().as_encoded_bytes()).into_bytes(),
                    medium,
                    ..two_by_one(Format::Png)
                },
            };

            assert!(job.names_a_file());
            assert!(matches!(
                job.refused_from_elsewhere().picture,
                Err(Error::NamedFromElsewhere)
            ));
        }

        assert!(fs::remove_file(&path).is_ok());
        assert!(
            !Job {
                command: two_by_one(Format::Png)
            }
            .names_a_file()
        );
    }

    #[test]
    fn shared_memory_that_was_not_sent_as_a_picture_is_left_where_it_is() {
        let folder = std::path::Path::new("/dev/shm");

        if !folder.is_dir() {
            return;
        }

        let name = format!("vibeterm-test-{}", process::id());
        let path = folder.join(&name);

        let sent = |bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();

            let _ = done(
                Command {
                    medium: Medium::SharedMemory,
                    ..two_by_one(Format::Rgba)
                },
                name.as_bytes(),
            );
            let is_left = path.exists();
            let _ = fs::remove_file(&path);

            is_left
        };

        assert!(!sent(&RED_AND_CLEAR));
        assert!(sent(&[7; 1 << 20]));
        assert!(sent(b"x"));
        assert!(sent(b"eight of a file with more to it"));
        assert!(!sent(&[&RED_AND_CLEAR[..], &[0; 4088]].concat()));
    }

    fn two_by_one(format: Format) -> Command {
        Command {
            format,
            width: 2,
            height: 1,
            ..Command::default()
        }
    }

    fn scratch(name: &str) -> PathBuf {
        env::temp_dir().join(format!("vibeterm-{}-{name}", process::id()))
    }

    #[test]
    fn a_picture_named_by_nothing_is_read_as_it_begins() {
        let job = |payload: &str| Job {
            command: Command {
                format: Format::AsItBegins,
                payload: payload.as_bytes().to_vec(),
                ..Command::default()
            },
        };
        let picture = job(A_JPEG).done().picture.unwrap();
        let red = picture.rgba()[0];
        let green = picture.rgba()[1];

        assert_eq!((picture.size().width, picture.size().height), (8, 8));
        assert!(red > 190 && green < 45);
        assert!(matches!(
            job("R0lGODlh").done().picture,
            Err(Error::OfAnotherFormat)
        ));
    }

    #[test]
    fn every_format_becomes_the_same_picture() {
        let mut compressed = ZlibEncoder::new(Vec::new(), Compression::fast());

        compressed.write_all(&RED_AND_CLEAR).unwrap();

        let squeezed = Command {
            is_compressed: true,
            ..two_by_one(Format::Rgba)
        };
        let sent = [
            done(two_by_one(Format::Rgba), &RED_AND_CLEAR),
            done(two_by_one(Format::Png), &as_png()),
            done(squeezed, &compressed.finish().unwrap()),
        ];

        for picture in sent {
            let picture = picture.unwrap();

            assert_eq!(picture.rgba(), RED_AND_CLEAR);
            assert_eq!(
                picture.size(),
                PixelSize {
                    width: 2,
                    height: 1
                }
            );
        }

        assert_eq!(
            done(two_by_one(Format::Rgb), &[1, 2, 3, 4, 5, 6])
                .unwrap()
                .rgba(),
            [1, 2, 3, 255, 4, 5, 6, 255]
        );
    }

    #[test]
    fn a_temporary_file_is_deleted_only_where_it_is_named_for_it() {
        let named = scratch("tty-graphics-protocol");
        let other = scratch("mine");
        let command = Command {
            medium: Medium::TemporaryFile,
            ..two_by_one(Format::Rgba)
        };

        for path in [&named, &other] {
            fs::write(path, RED_AND_CLEAR).unwrap();

            let picture = done(command.clone(), path.as_os_str().as_encoded_bytes());

            assert_eq!(picture.unwrap().rgba(), RED_AND_CLEAR);
        }

        let is_left = other.exists();

        fs::remove_file(&other).unwrap();

        assert!(!named.exists());
        assert!(is_left);
    }

    #[test]
    fn part_of_a_file_may_be_the_picture() {
        let path = scratch("part");
        let command = Command {
            medium: Medium::File,
            start: 3,
            length: 8,
            ..two_by_one(Format::Rgba)
        };

        fs::write(&path, [&[9, 9, 9], RED_AND_CLEAR.as_slice(), &[9]].concat()).unwrap();

        let picture = done(command, path.as_os_str().as_encoded_bytes());

        fs::remove_file(&path).unwrap();

        assert_eq!(picture.unwrap().rgba(), RED_AND_CLEAR);
    }

    #[test]
    fn a_device_a_folder_and_a_relative_path_are_never_read() {
        let by = |medium, sent: &[u8]| {
            done(
                Command {
                    medium,
                    ..two_by_one(Format::Rgba)
                },
                sent,
            )
        };

        assert!(matches!(
            by(Medium::File, b"/dev/zero"),
            Err(Error::NotARegularFile)
        ));
        assert!(matches!(
            by(Medium::File, b"/tmp"),
            Err(Error::NotARegularFile)
        ));
        assert!(matches!(
            by(Medium::File, b"etc/passwd"),
            Err(Error::NotAPath)
        ));
        assert!(matches!(
            by(Medium::SharedMemory, b"/../../etc/passwd"),
            Err(Error::NotAPath)
        ));
        assert!(matches!(
            by(Medium::File, b"/nowhere/picture"),
            Err(Error::Unreadable { .. })
        ));
    }

    #[test]
    fn a_picture_cut_short_is_refused() {
        assert!(matches!(
            done(two_by_one(Format::Rgba), &[0; 7]),
            Err(Error::WrongLength { .. })
        ));
        assert!(matches!(
            done(two_by_one(Format::Png), &as_png()[..40]),
            Err(Error::NotPng { .. })
        ));
        assert!(matches!(
            done(Command::default(), &[]),
            Err(Error::SizeOutOfRange { .. })
        ));
    }

    #[test]
    fn a_png_whose_header_claims_a_huge_size_is_refused_before_it_is_decoded() {
        let mut written = Vec::new();

        let mut encoder = png::Encoder::new(&mut written, 20_000, 20_000);

        encoder.set_color(png::ColorType::Grayscale);

        let mut writer = encoder.write_header().unwrap();

        writer.write_chunk(png::chunk::IDAT, &[0]).unwrap();
        drop(writer);

        assert!(matches!(
            done(two_by_one(Format::Png), &written),
            Err(Error::SizeOutOfRange {
                width: 20_000,
                height: 20_000,
                ..
            })
        ));
    }

    #[test]
    fn no_png_however_broken_does_harm() {
        let whole = as_png();
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;

        for _ in 0..3000 {
            let mut broken = whole.clone();

            for _ in 0..=seed % 4 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;

                let place = seed as usize % broken.len();

                broken[place] = (seed >> 32) as u8;
            }

            broken.truncate(1 + (seed >> 40) as usize % whole.len());

            let _ = done(two_by_one(Format::Png), &broken);
        }
    }

    fn as_jpeg() -> Vec<u8> {
        base64::decoded(A_JPEG.as_bytes()).unwrap()
    }

    fn jpeg_header_size(bytes: &[u8]) -> Option<PixelSize> {
        let mut decoder = JpegDecoder::new(ZCursor::new(bytes));

        decoder.decode_headers().ok()?;

        let (width, height) = decoder.dimensions()?;

        Some(PixelSize {
            width: width as u32,
            height: height as u32,
        })
    }

    #[test]
    fn a_jpeg_cut_at_any_length_is_refused_or_of_its_headers_size() {
        let whole = as_jpeg();
        let command = Command {
            format: Format::AsItBegins,
            ..Command::default()
        };

        assert!(matches!(
            done(command.clone(), &whole[..whole.len() / 2]),
            Err(Error::NotJpeg { .. })
        ));

        for length in 0..whole.len() {
            if let Ok(picture) = done(command.clone(), &whole[..length]) {
                assert_eq!(
                    picture.size(),
                    PixelSize {
                        width: 8,
                        height: 8
                    }
                );
            }
        }
    }

    #[test]
    fn no_jpeg_however_broken_does_harm() {
        let whole = as_jpeg();
        let command = Command {
            format: Format::AsItBegins,
            ..Command::default()
        };
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;

        for _ in 0..3000 {
            let mut broken = whole.clone();

            for _ in 0..=seed % 4 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;

                let place = seed as usize % broken.len();

                broken[place] = (seed >> 32) as u8;
            }

            broken.truncate(1 + (seed >> 40) as usize % whole.len());

            if let Ok(picture) = done(command.clone(), &broken) {
                assert_eq!(Some(picture.size()), jpeg_header_size(&broken));
            }
        }
    }

    fn without_its_quantization_tables(mut jpeg: Vec<u8>) -> Vec<u8> {
        const TABLE: [u8; 2] = [0xff, 0xdb];
        const PASSED_OVER: [u8; 2] = [0xff, 0xfe];

        while let Some(place) = jpeg.windows(2).position(|pair| pair == TABLE) {
            jpeg[place..place + 2].copy_from_slice(&PASSED_OVER);
        }

        jpeg
    }

    #[test]
    fn a_jpeg_whose_header_claims_a_huge_size_is_refused_before_allocating() {
        let whole = without_its_quantization_tables(as_jpeg());
        let sof = whole
            .windows(2)
            .position(|pair| pair == [0xff, 0xc0])
            .unwrap();

        let with_size = |width: u16, height: u16| {
            let mut huge = whole.clone();

            huge[sof + 5..sof + 7].copy_from_slice(&height.to_be_bytes());
            huge[sof + 7..sof + 9].copy_from_slice(&width.to_be_bytes());

            done(
                Command {
                    format: Format::AsItBegins,
                    ..Command::default()
                },
                &huge,
            )
        };

        assert!(matches!(
            with_size(12_000, 12_000),
            Err(Error::SizeOutOfRange { .. })
        ));
        assert!(matches!(
            with_size(u16::MAX, u16::MAX),
            Err(Error::NotJpeg { .. })
        ));
    }

    #[test]
    fn a_compressed_stream_that_unpacks_beyond_the_bound_is_refused() {
        let chunk = [0_u8; 1 << 20];
        let mut compressed = ZlibEncoder::new(Vec::new(), Compression::best());

        for _ in 0..(MOST_BYTES / chunk.len()) + 64 {
            compressed.write_all(&chunk).unwrap();
        }

        let mut payload = compressed.finish().unwrap();

        assert!(payload.len() < 1 << 20, "{}", payload.len());

        *payload.last_mut().unwrap() ^= 0xff;

        let header = format!("Gf=32,s=2,v=1,o=z;{}", base64::encoded(&payload));
        let command = Command::read(header.as_bytes()).unwrap();
        let outcome = Job { command }.done().picture;

        assert!(matches!(outcome, Err(Error::TooLarge { most: MOST_BYTES })));
    }

    struct Folder(PathBuf);

    impl Folder {
        fn under(parent: &Path, name: &str) -> Self {
            let path = parent.join(format!("vibeterm-{}-{name}", process::id()));

            let _ = fs::remove_dir_all(&path);

            fs::create_dir_all(&path).unwrap();

            Self(path)
        }

        fn join(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn compressed(bytes: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());

        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn a_temporary_symlink_is_never_deleted_wherever_it_sits() {
        let inside = Folder::under(&env::temp_dir(), "temp-link-inside");
        let outside = Folder::under(Path::new("/var/tmp"), "temp-link-outside");

        let real = inside.join("tty-graphics-protocol-real");
        let link_in_temp = inside.join("tty-graphics-protocol-link");
        let link_elsewhere = outside.join("tty-graphics-protocol-link");

        fs::write(&real, RED_AND_CLEAR).unwrap();
        symlink(&real, &link_in_temp).unwrap();
        symlink(&real, &link_elsewhere).unwrap();

        let command = Command {
            medium: Medium::TemporaryFile,
            ..two_by_one(Format::Rgba)
        };

        for link in [&link_in_temp, &link_elsewhere] {
            let picture = done(command.clone(), link.as_os_str().as_encoded_bytes());

            assert_eq!(picture.unwrap().rgba(), RED_AND_CLEAR);
            assert!(fs::symlink_metadata(link).is_ok());
            assert!(real.exists());
        }
    }

    #[test]
    fn a_temporary_file_that_cannot_be_read_or_is_not_regular_is_kept() {
        let folder = Folder::under(&env::temp_dir(), "temp-unreadable");
        let fifo = folder.join("tty-graphics-protocol-fifo");

        rustix::fs::mknodat(CWD, &fifo, FileType::Fifo, Mode::RUSR | Mode::WUSR, 0).unwrap();

        let command = Command {
            medium: Medium::TemporaryFile,
            ..two_by_one(Format::Rgba)
        };

        assert!(matches!(
            done(command.clone(), fifo.as_os_str().as_encoded_bytes()),
            Err(Error::NotARegularFile)
        ));
        assert!(fs::symlink_metadata(&fifo).is_ok());

        let locked = folder.join("tty-graphics-protocol-locked");

        fs::write(&locked, RED_AND_CLEAR).unwrap();
        fs::set_permissions(&locked, Permissions::from_mode(0o000)).unwrap();

        let read = done(command, locked.as_os_str().as_encoded_bytes());
        let kept = locked.exists();

        fs::set_permissions(&locked, Permissions::from_mode(0o600)).unwrap();

        if read.is_err() {
            assert!(kept);
        }
    }

    #[test]
    fn shared_memory_as_png_is_deleted_only_when_nothing_follows_it() {
        let folder = Path::new("/dev/shm");

        if !folder.is_dir() {
            return;
        }

        let name = format!("vibeterm-png-{}", process::id());
        let path = folder.join(&name);
        let png = as_png();

        let is_left = |bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();

            let picture = done(
                Command {
                    medium: Medium::SharedMemory,
                    ..two_by_one(Format::Png)
                },
                name.as_bytes(),
            );
            let left = path.exists();
            let _ = fs::remove_file(&path);

            assert_eq!(picture.unwrap().rgba(), RED_AND_CLEAR);
            left
        };

        assert!(!is_left(&png));
        assert!(!is_left(&[png.as_slice(), &[0; 4096]].concat()));
        assert!(is_left(&[png.as_slice(), b"extra"].concat()));
        assert!(is_left(&[png.as_slice(), &vec![0; (1 << 16) + 1]].concat()));
    }

    #[test]
    fn compressed_shared_memory_is_deleted_only_when_nothing_extra_lies_in_or_after_it() {
        let folder = Path::new("/dev/shm");

        if !folder.is_dir() {
            return;
        }

        let name = format!("vibeterm-zlib-{}", process::id());
        let path = folder.join(&name);

        let is_left = |format: Format, bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();

            let picture = done(
                Command {
                    medium: Medium::SharedMemory,
                    is_compressed: true,
                    ..two_by_one(format)
                },
                name.as_bytes(),
            );
            let left = path.exists();
            let _ = fs::remove_file(&path);

            assert_eq!(picture.unwrap().rgba(), RED_AND_CLEAR);
            left
        };

        let rgba_z = compressed(&RED_AND_CLEAR);
        let rgba_with_extra = compressed(&[RED_AND_CLEAR.as_slice(), &[0]].concat());
        let png = as_png();
        let png_z = compressed(&png);
        let png_with_extra = compressed(&[png.as_slice(), b"extra"].concat());

        assert!(!is_left(Format::Rgba, &rgba_z));
        assert!(!is_left(
            Format::Rgba,
            &[rgba_z.as_slice(), &[0; 4096]].concat()
        ));
        assert!(is_left(
            Format::Rgba,
            &[rgba_z.as_slice(), b"tail"].concat()
        ));
        assert!(is_left(Format::Rgba, &rgba_with_extra));
        assert!(!is_left(Format::Png, &png_z));
        assert!(is_left(Format::Png, &png_with_extra));
    }

    #[test]
    fn shared_memory_at_an_offset_is_deleted_only_when_what_lies_around_it_is_zero() {
        let folder = Path::new("/dev/shm");

        if !folder.is_dir() {
            return;
        }

        let name = format!("vibeterm-offset-{}", process::id());
        let path = folder.join(&name);

        let is_left = |start: u32, length: u32, bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();

            let picture = done(
                Command {
                    medium: Medium::SharedMemory,
                    start,
                    length,
                    ..two_by_one(Format::Rgba)
                },
                name.as_bytes(),
            );
            let left = path.exists();
            let _ = fs::remove_file(&path);

            assert_eq!(picture.unwrap().rgba(), RED_AND_CLEAR);
            left
        };

        assert!(!is_left(
            16,
            0,
            &[&[0; 16], RED_AND_CLEAR.as_slice()].concat()
        ));
        assert!(!is_left(
            16,
            8,
            &[&[0; 16], RED_AND_CLEAR.as_slice(), &[0; 32]].concat()
        ));
        assert!(is_left(
            16,
            0,
            &[&[1; 16], RED_AND_CLEAR.as_slice()].concat()
        ));
        assert!(is_left(
            (1 << 16) + 1,
            0,
            &[vec![0; (1 << 16) + 1].as_slice(), RED_AND_CLEAR.as_slice()].concat()
        ));
        assert!(is_left(
            16,
            8,
            &[&[0; 16], RED_AND_CLEAR.as_slice(), &[0; 8], &[1]].concat()
        ));
    }

    #[test]
    fn shared_memory_accessed_through_a_symlink_is_never_deleted() {
        let folder = Path::new("/dev/shm");

        if !folder.is_dir() {
            return;
        }

        let real_name = format!("vibeterm-shm-real-{}", process::id());
        let link_name = format!("vibeterm-shm-link-{}", process::id());
        let real = folder.join(&real_name);
        let link = folder.join(&link_name);

        let _ = fs::remove_file(&link);

        fs::write(&real, RED_AND_CLEAR).unwrap();
        symlink(&real, &link).unwrap();

        let picture = done(
            Command {
                medium: Medium::SharedMemory,
                ..two_by_one(Format::Rgba)
            },
            link_name.as_bytes(),
        );
        let link_kept = fs::symlink_metadata(&link).is_ok();
        let real_kept = real.exists();

        let _ = fs::remove_file(&link);
        let _ = fs::remove_file(&real);

        assert_eq!(picture.unwrap().rgba(), RED_AND_CLEAR);
        assert!(link_kept);
        assert!(real_kept);
    }
}
