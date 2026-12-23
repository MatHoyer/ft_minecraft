use std::{
    io::{self, Read, Write},
    sync::Arc,
};

use glam::{DVec3, IVec2, IVec3};
use world::{Block, CHUNK_VOLUME, Chunk, Column};

/// Can be turned into bytes and back.
pub trait Wire: Sized {
    fn write(&self, out: &mut Vec<u8>);
    /// Takes bytes from the front of `input`. None if they make no sense: they
    /// come from the network, so they can be anything.
    fn read(input: &mut &[u8]) -> Option<Self>;
}

/// Defines enums and structs together with their conversion to bytes.
macro_rules! wire {
    ($($(#[$meta:meta])* pub enum $name:ident {
        $($(#[$variant_meta:meta])* $variant:ident { $($field:ident: $type:ty),* $(,)? },)*
    })*) => {$(
        $(#[$meta])*
        #[derive(Clone)]
        pub enum $name {
            $($(#[$variant_meta])* $variant { $($field: $type),* },)*
        }

        impl $crate::Wire for $name {
            fn write(&self, out: &mut Vec<u8>) {
                let mut number = 0u8;
                $(
                    if let Self::$variant { $($field),* } = self {
                        out.push(number);
                        $($field.write(out);)*
                        return;
                    }
                    number += 1;
                )*
                let _ = number;
            }

            fn read(input: &mut &[u8]) -> Option<Self> {
                let wanted = u8::read(input)?;
                let mut number = 0u8;
                $(
                    if number == wanted {
                        return Some(Self::$variant { $($field: $crate::Wire::read(input)?),* });
                    }
                    number += 1;
                )*
                let _ = number;
                None
            }
        }
    )*};
    ($($(#[$meta:meta])* pub struct $name:ident {
        $($(#[$field_meta:meta])* pub $field:ident: $type:ty,)*
    })*) => {$(
        $(#[$meta])*
        #[derive(Clone)]
        pub struct $name {
            $($(#[$field_meta])* pub $field: $type,)*
        }

        impl $crate::Wire for $name {
            fn write(&self, out: &mut Vec<u8>) {
                $(self.$field.write(out);)*
            }

            fn read(input: &mut &[u8]) -> Option<Self> {
                Some(Self { $($field: $crate::Wire::read(input)?),* })
            }
        }
    )*};
}
pub(crate) use wire;

macro_rules! numbers {
    ($($type:ty)*) => {$(
        impl Wire for $type {
            fn write(&self, out: &mut Vec<u8>) {
                out.extend(self.to_le_bytes());
            }

            fn read(input: &mut &[u8]) -> Option<Self> {
                Some(Self::from_le_bytes(*input.split_off(..size_of::<Self>())?.first_chunk()?))
            }
        }
    )*};
}
numbers!(u8 u16 u32 i32 f32 f64);

impl Wire for bool {
    fn write(&self, out: &mut Vec<u8>) {
        out.push(*self as u8);
    }

    fn read(input: &mut &[u8]) -> Option<Self> {
        Some(u8::read(input)? != 0)
    }
}

/// Comes before the numbers that need two bytes. The others only take one, as
/// when all of them did: worlds from that time can be read.
const TWO_BYTES: u8 = u8::MAX;

pub(crate) fn write_number(number: u16, out: &mut Vec<u8>) {
    match u8::try_from(number) {
        Ok(small) if small != TWO_BYTES => out.push(small),
        _ => {
            out.push(TWO_BYTES);
            number.write(out);
        }
    }
}

pub(crate) fn read_number(input: &mut &[u8]) -> Option<u16> {
    match u8::read(input)? {
        TWO_BYTES => u16::read(input),
        small => Some(small.into()),
    }
}

impl Wire for Block {
    fn write(&self, out: &mut Vec<u8>) {
        write_number(*self as u16, out);
    }

    fn read(input: &mut &[u8]) -> Option<Self> {
        Block::from_number(read_number(input)?)
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn write(&self, out: &mut Vec<u8>) {
        (self.len() as u32).write(out);
        self.iter().for_each(|item| item.write(out));
    }

    fn read(input: &mut &[u8]) -> Option<Self> {
        // Not reserving memory: the length may be a lie.
        (0..u32::read(input)?).map(|_| T::read(input)).collect()
    }
}

impl Wire for String {
    fn write(&self, out: &mut Vec<u8>) {
        (self.len() as u32).write(out);
        out.extend(self.as_bytes());
    }

    fn read(input: &mut &[u8]) -> Option<Self> {
        String::from_utf8(Vec::read(input)?).ok()
    }
}

impl Wire for IVec2 {
    fn write(&self, out: &mut Vec<u8>) {
        self.to_array().iter().for_each(|n| n.write(out));
    }

    fn read(input: &mut &[u8]) -> Option<Self> {
        Some(Self::new(Wire::read(input)?, Wire::read(input)?))
    }
}

impl Wire for IVec3 {
    fn write(&self, out: &mut Vec<u8>) {
        self.to_array().iter().for_each(|n| n.write(out));
    }

    fn read(input: &mut &[u8]) -> Option<Self> {
        Some(Self::new(
            Wire::read(input)?,
            Wire::read(input)?,
            Wire::read(input)?,
        ))
    }
}

impl Wire for DVec3 {
    fn write(&self, out: &mut Vec<u8>) {
        self.to_array().iter().for_each(|n| n.write(out));
    }

    /// Refuses infinity and "not a number": one of them would spread everywhere.
    fn read(input: &mut &[u8]) -> Option<Self> {
        Some(Self::new(
            Wire::read(input)?,
            Wire::read(input)?,
            Wire::read(input)?,
        ))
        .filter(|position| position.is_finite())
    }
}

/// Blocks are often the same as the previous one, so we send (count, block).
impl Wire for Arc<Chunk> {
    fn write(&self, out: &mut Vec<u8>) {
        for run in self.to_blocks().chunk_by(|a, b| a == b) {
            (run.len() as u16).write(out);
            run[0].write(out);
        }
    }

    fn read(input: &mut &[u8]) -> Option<Self> {
        let mut blocks = Vec::with_capacity(CHUNK_VOLUME);
        while blocks.len() < CHUNK_VOLUME {
            let count = u16::read(input)? as usize;
            let block = Block::read(input)?;
            if count == 0 || blocks.len() + count > CHUNK_VOLUME {
                return None;
            }
            blocks.resize(blocks.len() + count, block);
        }
        let blocks = blocks.into_boxed_slice().try_into().ok()?;
        Some(Arc::new(Chunk::from_blocks(blocks)))
    }
}

impl Wire for Column {
    fn write(&self, out: &mut Vec<u8>) {
        self.iter().for_each(|chunk| chunk.write(out));
    }

    fn read(input: &mut &[u8]) -> Option<Self> {
        let chunks: Option<Vec<_>> = (0..world::COLUMN_CHUNKS)
            .map(|_| Wire::read(input))
            .collect();
        chunks?.try_into().ok()
    }
}

/// Sends a message, with its length in front.
pub fn send(stream: &mut impl Write, message: &impl Wire) -> io::Result<()> {
    let mut bytes = vec![0; 4];
    message.write(&mut bytes);
    let length = (bytes.len() - 4) as u32;
    bytes[..4].copy_from_slice(&length.to_le_bytes());
    stream.write_all(&bytes)
}

/// Waits for a message. Refuses those longer than `max_length`.
pub fn receive<T: Wire>(stream: &mut impl Read, max_length: u32) -> io::Result<T> {
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length);
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid message");
    if length > max_length {
        return Err(invalid());
    }
    let mut bytes = vec![0; length as usize];
    stream.read_exact(&mut bytes)?;
    let mut input = bytes.as_slice();
    T::read(&mut input)
        .filter(|_| input.is_empty())
        .ok_or_else(invalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_numbers_take_one_byte_and_all_come_back() {
        for (number, size) in [(0, 1), (254, 1), (255, 3), (256, 3), (u16::MAX, 3)] {
            let mut bytes = Vec::new();
            write_number(number, &mut bytes);
            assert_eq!(bytes.len(), size, "{number}");
            assert_eq!(read_number(&mut bytes.as_slice()), Some(number));
        }
        assert_eq!(read_number(&mut [TWO_BYTES, 1].as_slice()), None);
    }
}
