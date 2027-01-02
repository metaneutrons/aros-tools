//! Bounded access to the one partition of an image file.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

/// The partition inside an image file.
///
/// FAT32 finds a name by reading its directory entry by entry, so a system tree
/// means many millions of tiny reads. They come from a bounded set of blocks in
/// memory. A write goes to the file at once and keeps those blocks current.
pub(super) struct PartitionStream {
    file: File,
    start: u64,
    length: u64,
    position: u64,
    /// Every block has one slot, the one its index modulo their number names.
    slots: Vec<Option<(u64, Vec<u8>)>>,
}

pub(super) const STREAM_BLOCK_BYTES: u64 = 64 * 1024;
pub(super) const STREAM_SLOTS: u64 = 256;

impl PartitionStream {
    pub(super) fn new(file: File, start: u64, length: u64) -> io::Result<Self> {
        let end = start.checked_add(length).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "partition range overflows u64")
        })?;
        if file.metadata()?.len() < end {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "partition extends beyond the image file",
            ));
        }
        Ok(Self {
            file,
            start,
            length,
            position: 0,
            slots: (0..STREAM_SLOTS).map(|_| None).collect(),
        })
    }

    /// The block with this index, from the file unless it is in memory.
    fn block(&mut self, index: u64) -> io::Result<&[u8]> {
        let slot = Self::slot(index)?;
        if !matches!(&self.slots[slot], Some((held, _)) if *held == index) {
            let offset = index * STREAM_BLOCK_BYTES;
            let length = usize::try_from(STREAM_BLOCK_BYTES.min(self.length - offset))
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
            let mut block = vec![0; length];
            self.file.seek(SeekFrom::Start(self.start + offset))?;
            self.file.read_exact(&mut block)?;
            self.slots[slot] = Some((index, block));
        }
        self.slots[slot]
            .as_ref()
            .map(|(_, block)| block.as_slice())
            .ok_or_else(|| io::Error::other("partition block is not in memory"))
    }

    fn slot(index: u64) -> io::Result<usize> {
        usize::try_from(index % STREAM_SLOTS)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))
    }

    /// Repeat in memory what was just written to the file at `position`.
    fn update_blocks(&mut self, mut position: u64, mut written: &[u8]) -> io::Result<()> {
        while !written.is_empty() {
            let (index, offset) = Self::block_position(position)?;
            let room = usize::try_from(STREAM_BLOCK_BYTES)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?
                - offset;
            let (part, rest) = written.split_at(room.min(written.len()));
            if let Some((held, block)) = &mut self.slots[Self::slot(index)?]
                && *held == index
            {
                block[offset..offset + part.len()].copy_from_slice(part);
            }
            position += part.len() as u64;
            written = rest;
        }
        Ok(())
    }

    fn block_position(position: u64) -> io::Result<(u64, usize)> {
        let offset = usize::try_from(position % STREAM_BLOCK_BYTES)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        Ok((position / STREAM_BLOCK_BYTES, offset))
    }

    fn absolute_position(&self) -> io::Result<u64> {
        self.start.checked_add(self.position).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "partition offset overflows u64",
            )
        })
    }

    fn bounded_buffer_length(&self, buffer_length: usize) -> io::Result<usize> {
        let buffer_length = u64::try_from(buffer_length).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "buffer length does not fit u64",
            )
        })?;
        let available = self.length - self.position;
        usize::try_from(available.min(buffer_length)).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "partition request does not fit usize",
            )
        })
    }
}

impl Read for PartitionStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let length = self.bounded_buffer_length(buffer.len())?;
        if length == 0 {
            return Ok(0);
        }
        let (index, offset) = Self::block_position(self.position)?;
        let available = &self.block(index)?[offset..];
        let read = length.min(available.len());
        buffer[..read].copy_from_slice(&available[..read]);
        self.position = self
            .position
            .checked_add(u64::try_from(read).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "read length does not fit u64")
            })?)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "partition read overflow"))?;
        Ok(read)
    }
}

impl Write for PartitionStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let length = self.bounded_buffer_length(buffer.len())?;
        if length == 0 {
            return Ok(0);
        }
        self.file.seek(SeekFrom::Start(self.absolute_position()?))?;
        let written = self.file.write(&buffer[..length])?;
        self.update_blocks(self.position, &buffer[..written])?;
        self.position = self
            .position
            .checked_add(u64::try_from(written).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "write length does not fit u64")
            })?)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "partition write overflow")
            })?;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Seek for PartitionStream {
    fn seek(&mut self, seek_from: SeekFrom) -> io::Result<u64> {
        let position = match seek_from {
            SeekFrom::Start(position) => i128::from(position),
            SeekFrom::Current(offset) => i128::from(self.position) + i128::from(offset),
            SeekFrom::End(offset) => i128::from(self.length) + i128::from(offset),
        };
        if position < 0 || position > i128::from(self.length) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek crosses the partition boundary",
            ));
        }
        self.position = u64::try_from(position).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek position does not fit u64",
            )
        })?;
        Ok(self.position)
    }
}
