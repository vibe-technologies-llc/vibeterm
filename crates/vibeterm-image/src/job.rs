use std::{
    env,
    ffi::OsStr,
    fs::{self, File},
    io::{Cursor, Read, Seek, SeekFrom},
    os::unix::ffi::OsStrExt,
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

        if picture.is_ok() {
            self.command.give_its_memory_back();
        }

        Done {
            picture,
            command: Command {
                payload: Vec::new(),
                ..self.command
            },
        }
    }
}

impl Command {
    fn give_its_memory_back(&self) {
        let named = (self.medium == Medium::SharedMemory)
            .then(|| base64::decoded(&self.payload).ok())
            .flatten()
            .and_then(|sent| shared_memory(&sent).ok());

        if let Some(path) = named
            && was_just_written(&path)
            && holds_only_a_picture(&path, self)
        {
            let _ = fs::remove_file(&path);
        }
    }
}

fn decoded(command: &Command) -> Result<Picture> {
    if command.medium == Medium::Raw {
        return of_format(&command.payload, command);
    }

    let sent = base64::decoded(&command.payload)?;

    let bytes = match command.medium {
        Medium::Direct | Medium::Raw => sent,
        Medium::File => read_from(&path_of(&sent)?, command)?,

        Medium::TemporaryFile => {
            let path = path_of(&sent)?;
            let read = read_from(&path, command);

            if may_be_deleted(&path) {
                let _ = fs::remove_file(&path);
            }

            read?
        }

        Medium::SharedMemory => {
            let path = shared_memory(&sent)?;

            read_from(&path, command)?
        }
    };

    let bytes = if command.is_compressed {
        read_at_most(ZlibDecoder::new(bytes.as_slice()), |source| {
            Error::NotCompressed { source }
        })?
    } else {
        bytes
    };

    of_format(&bytes, command)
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

fn may_be_deleted(path: &Path) -> bool {
    let Ok(real) = path.canonicalize() else {
        return false;
    };

    let is_named_for_it = real
        .file_name()
        .is_some_and(|name| name.to_string_lossy().contains(NAMED_FOR_THE_PROTOCOL));

    is_named_for_it
        && [
            PathBuf::from("/tmp"),
            PathBuf::from(SHARED_MEMORY),
            env::temp_dir(),
        ]
        .iter()
        .any(|folder| real.starts_with(folder))
}

fn was_just_written(path: &Path) -> bool {
    const LATELY: Duration = Duration::from_secs(60);

    fs::metadata(path)
        .and_then(|said| said.modified())
        .is_ok_and(|written| written.elapsed().is_ok_and(|since| since < LATELY))
}

fn holds_only_a_picture(path: &Path, command: &Command) -> bool {
    const A_PAGE: u64 = 1 << 16;

    let bytes_a_pixel = match command.format {
        Format::Rgb => 3,
        Format::Rgba => 4,
        Format::Png | Format::AsItBegins | Format::Sixel => return true,
    };

    if command.is_compressed {
        return true;
    }

    let end = u64::from(command.start)
        + u64::from(command.width) * u64::from(command.height) * bytes_a_pixel;
    let mut rest = Vec::new();

    let is_read = File::open(path).is_ok_and(|mut file| {
        file.seek(SeekFrom::Start(end)).is_ok()
            && file.take(A_PAGE + 1).read_to_end(&mut rest).is_ok()
    });

    is_read && rest.len() as u64 <= A_PAGE && rest.iter().all(|byte| *byte == 0)
}

fn read_from(path: &Path, command: &Command) -> Result<Vec<u8>> {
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

    if command.length > 0 {
        read_at_most(file.take(u64::from(command.length)), unreadable)
    } else {
        read_at_most(file, unreadable)
    }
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

    use std::{env, fs, io::Write, path::PathBuf, process};

    use flate2::{Compression, write::ZlibEncoder};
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
}
