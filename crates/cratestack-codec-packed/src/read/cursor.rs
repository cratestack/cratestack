//! One row of bytes, read the way the format says: a bit byte is taken where
//! its first bit is needed, bytes are taken from the front.

use std::ops::{Deref, DerefMut};

use crate::error::Refused;
use crate::limits::{Budget, Limits};
use crate::shape::Shape;

/// A reader of a body, with a shape, the limits and the budget of the
/// message. It reaches the bytes and bits through [`Cursor`]. The cursor is
/// borrowed so that the answer of a batch can go on from one group to the
/// next with the bit byte that is still open.
pub(crate) struct Reader<'d, 'r> {
    pub(super) shape: &'r Shape,
    pub(super) limits: &'r Limits,
    pub(super) budget: &'r mut Budget,
    pub(super) depth: u32,
    pub(super) holds: crate::apart::Cache,
    cursor: &'r mut Cursor<'d>,
}

impl<'d, 'r> Reader<'d, 'r> {
    pub(crate) fn new(
        shape: &'r Shape,
        cursor: &'r mut Cursor<'d>,
        budget: &'r mut Budget,
        limits: &'r Limits,
    ) -> Self {
        Self {
            shape,
            limits,
            budget,
            depth: 0,
            holds: Default::default(),
            cursor,
        }
    }
}

impl<'d> Deref for Reader<'d, '_> {
    type Target = Cursor<'d>;
    fn deref(&self) -> &Cursor<'d> {
        self.cursor
    }
}

impl DerefMut for Reader<'_, '_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.cursor
    }
}

/// The bytes and bits of one body, without a shape.
pub(crate) struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
    byte: u8,
    used: u8,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            at: 0,
            byte: 0,
            used: 8,
        }
    }

    pub(crate) fn position(&self) -> usize {
        self.at
    }

    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], Refused> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.data.len());
        let Some(end) = end else {
            return Err(Refused::invalid("the body ends early"));
        };
        let out = &self.data[self.at..end];
        self.at = end;
        Ok(out)
    }

    pub(crate) fn bit(&mut self) -> Result<bool, Refused> {
        if self.used == 8 {
            self.byte = self.take(1)?[0];
            self.used = 0;
        }
        let v = (self.byte >> self.used) & 1 == 1;
        self.used += 1;
        Ok(v)
    }

    /// A number of `n` bits, lowest first. It may go over from one bit byte
    /// into the next.
    pub(crate) fn bits(&mut self, n: u32) -> Result<u32, Refused> {
        let mut v = 0;
        for j in 0..n {
            v |= u32::from(self.bit()?) << j;
        }
        Ok(v)
    }

    /// Unsigned LEB128 in its shortest form, at most `longest` bytes.
    pub(crate) fn varint(&mut self, longest: u32) -> Result<u128, Refused> {
        let mut v = 0u128;
        for n in 0..longest {
            let x = self.take(1)?[0];
            v |= u128::from(x & 127) << (7 * n);
            if x < 128 {
                if x == 0 && n > 0 {
                    return Err(Refused::invalid("a number is not in its shortest form"));
                }
                return Ok(v);
            }
        }
        Err(Refused::invalid("a number is too long"))
    }

    /// A length: never longer than the bytes that are left, so memory is
    /// never reserved for bytes that are not there.
    pub(crate) fn count(&mut self) -> Result<usize, Refused> {
        let v = self.varint(5)?;
        match usize::try_from(v) {
            Ok(n) if n <= self.data.len() - self.at => Ok(n),
            _ => Err(Refused::invalid("a length is longer than the body")),
        }
    }

    /// At the end every byte is used, and the unused bits are 0.
    pub(crate) fn end(&self) -> Result<(), Refused> {
        if self.at != self.data.len() {
            return Err(Refused::invalid(format!(
                "{} bytes left over",
                self.data.len() - self.at
            )));
        }
        if self.used < 8 && self.byte >> self.used != 0 {
            return Err(Refused::invalid("unused bits are not 0"));
        }
        Ok(())
    }
}
