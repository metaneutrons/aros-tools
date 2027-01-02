//! Put the entries `.` and `..` of a FAT32 partition where they belong.
//!
//! They have to be the first two entries of every directory, and the second one
//! names cluster zero when it means the root. The FAT library writes an entry for
//! a long name before each of them and the real cluster of the root. Most systems
//! read that anyway, a filesystem check reports every directory.

use std::io::{self, Read, Seek, SeekFrom, Write};

const ENTRY_BYTES: usize = 32;
const DIRECTORY: u8 = 0x10;
const LONG_NAME: u8 = 0x0f;
const DELETED: u8 = 0xe5;
const DOT: &[u8; 11] = b".          ";
const DOT_DOT: &[u8; 11] = b"..         ";

struct Geometry {
    fat_start: u64,
    data_start: u64,
    cluster_bytes: usize,
    cluster_count: u32,
    root: u32,
}

/// Correct every directory below the root.
///
/// # Errors
///
/// Returns an I/O error, or `InvalidData` for a directory that looks neither like
/// one of the library nor like a correct one.
pub(super) fn correct_dot_entries<T: Read + Write + Seek>(partition: &mut T) -> io::Result<()> {
    let geometry = Geometry::read(partition)?;
    let mut pending = vec![(geometry.root, geometry.root)];
    let mut seen = 0_u32;
    while let Some((directory, parent)) = pending.pop() {
        seen += 1;
        if seen > geometry.cluster_count {
            return Err(invalid("the directories form a loop"));
        }
        if directory != geometry.root {
            correct_directory(partition, &geometry, directory, parent)?;
        }
        let mut cluster = directory;
        let mut length = 0_u32;
        'chain: loop {
            length += 1;
            if length > geometry.cluster_count {
                return Err(invalid("a cluster chain forms a loop"));
            }
            let mut content = vec![0; geometry.cluster_bytes];
            partition.seek(SeekFrom::Start(geometry.offset(cluster)?))?;
            partition.read_exact(&mut content)?;
            for entry in content.as_chunks::<ENTRY_BYTES>().0 {
                if entry[0] == 0 {
                    break 'chain;
                }
                if entry[0] != DELETED
                    && entry[11] != LONG_NAME
                    && entry[11] & DIRECTORY != 0
                    && &entry[..11] != DOT
                    && &entry[..11] != DOT_DOT
                {
                    pending.push((first_cluster(entry), directory));
                }
            }
            let Some(next) = geometry.next(partition, cluster)? else {
                break;
            };
            cluster = next;
        }
    }
    Ok(())
}

fn correct_directory<T: Read + Write + Seek>(
    partition: &mut T,
    geometry: &Geometry,
    directory: u32,
    parent: u32,
) -> io::Result<()> {
    let start = geometry.offset(directory)?;
    let mut head = [0; 4 * ENTRY_BYTES];
    partition.seek(SeekFrom::Start(start))?;
    partition.read_exact(&mut head)?;
    let name = |index: usize| &head[index * ENTRY_BYTES..index * ENTRY_BYTES + 11];
    let long = |index: usize| head[index * ENTRY_BYTES + 11] == LONG_NAME;
    let mut corrected = if name(0) == DOT && name(1) == DOT_DOT {
        head
    } else if long(0) && name(1) == DOT && long(2) && name(3) == DOT_DOT {
        let mut corrected = [0; 4 * ENTRY_BYTES];
        for (to, from) in [(0, 1), (1, 3), (2, 0), (3, 2)] {
            corrected[to * ENTRY_BYTES..(to + 1) * ENTRY_BYTES]
                .copy_from_slice(&head[from * ENTRY_BYTES..(from + 1) * ENTRY_BYTES]);
        }
        corrected[2 * ENTRY_BYTES] = DELETED;
        corrected[3 * ENTRY_BYTES] = DELETED;
        corrected
    } else {
        return Err(invalid("a directory does not start with its own entries"));
    };
    let parent = if parent == geometry.root { 0 } else { parent };
    let bytes = parent.to_le_bytes();
    corrected[ENTRY_BYTES + 20..ENTRY_BYTES + 22].copy_from_slice(&bytes[2..]);
    corrected[ENTRY_BYTES + 26..ENTRY_BYTES + 28].copy_from_slice(&bytes[..2]);
    partition.seek(SeekFrom::Start(start))?;
    partition.write_all(&corrected)
}

impl Geometry {
    fn read<T: Read + Seek>(partition: &mut T) -> io::Result<Self> {
        let mut boot = [0; 512];
        partition.seek(SeekFrom::Start(0))?;
        partition.read_exact(&mut boot)?;
        let half = |at: usize| u16::from_le_bytes([boot[at], boot[at + 1]]);
        let word =
            |at: usize| u32::from_le_bytes([boot[at], boot[at + 1], boot[at + 2], boot[at + 3]]);
        let sector = u64::from(half(11));
        let cluster = sector * u64::from(boot[13]);
        let fat_start = sector * u64::from(half(14));
        let data_start = fat_start + u64::from(boot[16]) * u64::from(word(36)) * sector;
        let data = (u64::from(word(32)) * sector).checked_sub(data_start);
        let (Some(data), true) = (data, cluster >= 4 * ENTRY_BYTES as u64) else {
            return Err(invalid("the FAT32 geometry is not usable"));
        };
        Ok(Self {
            fat_start,
            data_start,
            cluster_bytes: usize::try_from(cluster).map_err(io::Error::other)?,
            cluster_count: u32::try_from(data / cluster).map_err(io::Error::other)?,
            root: word(44),
        })
    }

    fn offset(&self, cluster: u32) -> io::Result<u64> {
        match cluster.checked_sub(2) {
            Some(index) if index < self.cluster_count => {
                Ok(self.data_start + u64::from(index) * self.cluster_bytes as u64)
            }
            _ => Err(invalid("a directory names a cluster outside the partition")),
        }
    }

    fn next<T: Read + Seek>(&self, partition: &mut T, cluster: u32) -> io::Result<Option<u32>> {
        let mut entry = [0; 4];
        partition.seek(SeekFrom::Start(self.fat_start + u64::from(cluster) * 4))?;
        partition.read_exact(&mut entry)?;
        let next = u32::from_le_bytes(entry) & 0x0fff_ffff;
        Ok((next < 0x0fff_fff8).then_some(next))
    }
}

const fn first_cluster(entry: &[u8]) -> u32 {
    u32::from_le_bytes([entry[26], entry[27], entry[20], entry[21]])
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
