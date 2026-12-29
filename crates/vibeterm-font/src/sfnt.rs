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
        .map(|offset| face_at(&file, offset, wanted))
        .collect()
}

pub fn tables_of(path: &Path, index: usize, wanted: &[&[u8; 4]]) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let offset = faces_in(&file)?.get(index).copied();

    face_at(&file, offset.ok_or(io::ErrorKind::NotFound)?, wanted)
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

fn face_at(file: &File, offset: u64, wanted: &[&[u8; 4]]) -> io::Result<Vec<u8>> {
    let mut header = [0; HEADER];

    file.read_exact_at(&mut header, offset)?;

    let count = u16::from_be_bytes([header[4], header[5]]).min(MOST_TABLES);
    let mut records = vec![0; RECORD * usize::from(count)];

    file.read_exact_at(&mut records, offset + HEADER as u64)?;

    let kept: Vec<&[u8]> = records
        .as_chunks::<RECORD>()
        .0
        .iter()
        .map(<[u8; RECORD]>::as_slice)
        .filter(|record| wanted.iter().any(|tag| record[..4] == **tag))
        .filter(|record| number(record, 12) <= LARGEST_TABLE)
        .collect();

    let mut face = header.to_vec();
    let mut tables = Vec::new();
    let first_table = HEADER + RECORD * kept.len();

    face[4..6].copy_from_slice(&(kept.len() as u16).to_be_bytes());

    for record in kept {
        let length = number(record, 12);
        let at = tables.len();

        tables.resize(at + (length as usize).next_multiple_of(4), 0);
        file.read_exact_at(
            &mut tables[at..at + length as usize],
            u64::from(number(record, 8)),
        )?;
        face.extend_from_slice(&record[..8]);
        face.extend_from_slice(&((first_table + at) as u32).to_be_bytes());
        face.extend_from_slice(&length.to_be_bytes());
    }

    face.append(&mut tables);
    Ok(face)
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
