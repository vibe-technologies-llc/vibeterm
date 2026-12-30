use std::{fs::File, io, os::unix::fs::FileExt, path::Path};

const COLLECTION: &[u8; 4] = b"ttcf";
const MOST_FACES: u32 = 256;
const MOST_TABLES: u16 = 128;
const LARGEST_TABLE: u32 = 8 << 20;
const HEADER: usize = 12;
const RECORD: usize = 16;

pub fn tables_alone(path: &Path, wanted: &[&[u8; 4]]) -> io::Result<Vec<Vec<u8>>> {
    let file = File::open(path)?;

    faces_in(&file)?
        .into_iter()
        .map(|offset| face_at(&file, offset, |record| is_wanted(record, wanted)))
        .collect()
}

pub fn tables_of(path: &Path, index: usize, wanted: &[&[u8; 4]]) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let offset = faces_in(&file)?.get(index).copied();

    face_at(&file, offset.ok_or(io::ErrorKind::NotFound)?, |record| {
        is_wanted(record, wanted)
    })
}

pub fn face_out_of_a_collection(path: &Path, index: usize) -> io::Result<Option<Vec<u8>>> {
    let file = File::open(path)?;
    let mut start = [0; COLLECTION.len()];

    file.read_exact_at(&mut start, 0)?;

    if start != *COLLECTION {
        return Ok(None);
    }

    let offset = faces_in(&file)?.get(index).copied();

    face_at(&file, offset.ok_or(io::ErrorKind::NotFound)?, |_| true).map(Some)
}

fn is_wanted(record: &[u8], wanted: &[&[u8; 4]]) -> bool {
    wanted.iter().any(|tag| record[..4] == **tag) && number(record, 12) <= LARGEST_TABLE
}

fn faces_in(file: &File) -> io::Result<Vec<u64>> {
    let mut start = [0; HEADER];

    file.read_exact_at(&mut start, 0)?;

    if &start[..4] != COLLECTION {
        return Ok(vec![0]);
    }

    let count = number(&start, 8).min(MOST_FACES);
    let mut offsets = vec![0; 4 * count as usize];

    file.read_exact_at(&mut offsets, HEADER as u64)?;

    Ok((0..count as usize)
        .map(|face| u64::from(number(&offsets, 4 * face)))
        .collect())
}

fn face_at(file: &File, offset: u64, is_kept: impl Fn(&[u8]) -> bool) -> io::Result<Vec<u8>> {
    let mut header = [0; HEADER];

    file.read_exact_at(&mut header, offset)?;

    let count = u16::from_be_bytes([header[4], header[5]]).min(MOST_TABLES);
    let mut records = vec![0; RECORD * usize::from(count)];

    file.read_exact_at(&mut records, offset + HEADER as u64)?;

    let end_of_the_file = file.metadata()?.len();
    let kept: Vec<&[u8]> = records
        .as_chunks::<RECORD>()
        .0
        .iter()
        .map(<[u8; RECORD]>::as_slice)
        .filter(|record| is_kept(record))
        .filter(|record| {
            u64::from(number(record, 8)) + u64::from(number(record, 12)) <= end_of_the_file
        })
        .collect();

    let claimed: u64 = kept
        .iter()
        .map(|record| u64::from(number(record, 12)))
        .sum();

    if claimed > end_of_the_file {
        return Err(io::ErrorKind::InvalidData.into());
    }

    let first_table = HEADER + RECORD * kept.len();
    let tables: usize = kept.iter().map(|record| room_for(record)).sum();

    let mut face = vec![0; first_table + tables];
    let mut at = first_table;

    header[4..6].copy_from_slice(&(kept.len() as u16).to_be_bytes());
    face[..HEADER].copy_from_slice(&header);

    for (place, record) in kept.into_iter().enumerate() {
        let length = number(record, 12) as usize;
        let ours = &mut face[HEADER + RECORD * place..][..RECORD];

        ours.copy_from_slice(record);
        ours[8..12].copy_from_slice(&(at as u32).to_be_bytes());
        file.read_exact_at(&mut face[at..at + length], u64::from(number(record, 8)))?;
        at += room_for(record);
    }

    Ok(face)
}

fn room_for(record: &[u8]) -> usize {
    (number(record, 12) as usize).next_multiple_of(4)
}

fn number(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

pub fn has_any(path: &Path, index: usize, wanted: &[&[u8; 4]]) -> io::Result<bool> {
    let file = File::open(path)?;
    let mut start = [0; HEADER];

    file.read_exact_at(&mut start, 0)?;

    let offset = if &start[..4] == COLLECTION {
        let mut offset = [0; 4];

        file.read_exact_at(&mut offset, (HEADER + 4 * index) as u64)?;
        u64::from(u32::from_be_bytes(offset))
    } else {
        0
    };

    file.read_exact_at(&mut start, offset)?;

    let count = u16::from_be_bytes([start[4], start[5]]).min(MOST_TABLES);
    let mut records = vec![0; RECORD * usize::from(count)];

    file.read_exact_at(&mut records, offset + HEADER as u64)?;

    Ok(records
        .as_chunks::<RECORD>()
        .0
        .iter()
        .map(<[u8; RECORD]>::as_slice)
        .any(|record| wanted.iter().any(|tag| record[..4] == **tag)))
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use super::{COLLECTION, HEADER, RECORD, face_out_of_a_collection, number};

    fn collection(tables: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let offset = HEADER + 8;
        let first = offset + HEADER + RECORD * tables.len();
        let mut file = COLLECTION.to_vec();

        file.extend([0, 1, 0, 0, 0, 0, 0, 2]);
        file.extend((offset as u32).to_be_bytes());
        file.extend((offset as u32).to_be_bytes());
        file.extend([0, 1, 0, 0, 0, tables.len() as u8, 0, 0, 0, 0, 0, 0]);

        let mut at = first;

        for (tag, table) in tables {
            file.extend(**tag);
            file.extend([0; 4]);
            file.extend((at as u32).to_be_bytes());
            file.extend((table.len() as u32).to_be_bytes());
            at += table.len();
        }

        file.extend(tables.iter().flat_map(|(_, table)| table.iter()));
        file
    }

    #[test]
    fn a_face_out_of_a_collection_is_never_longer_than_its_file() {
        let path = env::temp_dir().join(format!("vibeterm-overlapping-{}", process::id()));
        let table = vec![7; 4096];
        let tables: Vec<(&[u8; 4], &[u8])> = vec![(b"glyf", &table); 2];
        let mut file = collection(&tables);
        let first_record = HEADER + 8 + HEADER;
        let second_offset = first_record + RECORD + 8;

        file.truncate(file.len() - table.len());
        file.copy_within(first_record + 8..first_record + 12, second_offset);
        fs::write(&path, &file).unwrap();

        let taken = face_out_of_a_collection(&path, 0);

        fs::remove_file(&path).unwrap();

        assert!(
            taken.is_err(),
            "{:?}",
            taken.map(|face| face.map(|face| face.len()))
        );
    }

    #[test]
    fn a_collection_pointing_outside_its_file_gives_no_bytes_of_it() {
        let path = env::temp_dir().join(format!("vibeterm-outside-{}", process::id()));
        let file = collection(&[(b"glyf", b"outlines")]);
        let first_face = HEADER;
        let first_record = HEADER + 8 + HEADER;

        for outside in [file.len() as u32, u32::MAX] {
            let mut pointing = file.clone();

            pointing[first_face..first_face + 4].copy_from_slice(&outside.to_be_bytes());
            fs::write(&path, &pointing).unwrap();

            assert!(face_out_of_a_collection(&path, 0).is_err(), "{outside}");

            for field in [8, 12] {
                let mut pointing = file.clone();
                let at = first_record + field;

                pointing[at..at + 4].copy_from_slice(&outside.to_be_bytes());
                fs::write(&path, &pointing).unwrap();

                let face = face_out_of_a_collection(&path, 0).unwrap().unwrap();

                assert_eq!(face.len(), HEADER, "{outside} at {field}");
            }
        }

        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_face_is_taken_out_of_a_collection_with_its_own_tables_alone() {
        let path = env::temp_dir().join(format!("vibeterm-collection-{}", process::id()));
        let mut file = collection(&[(b"cmap", b"abcde"), (b"glyf", b"outlines")]);

        file.extend([7; 4096]);
        fs::write(&path, &file).unwrap();

        let face = face_out_of_a_collection(&path, 1).unwrap().unwrap();
        let table = |place: usize| {
            let record = &face[HEADER + RECORD * place..][..RECORD];
            let at = number(record, 8) as usize;

            &face[at..at + number(record, 12) as usize]
        };

        assert_eq!((table(0), table(1)), (&b"abcde"[..], &b"outlines"[..]));
        assert!(face.len() < 80, "{}", face.len());
        assert!(face_out_of_a_collection(&path, 2).is_err());

        fs::write(&path, b"OTTO and no collection").unwrap();

        assert!(face_out_of_a_collection(&path, 0).unwrap().is_none());

        fs::remove_file(&path).unwrap();
    }
}
