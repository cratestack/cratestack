//! The set of shapes a server serves. A header names a shape by its prefix, so
//! two different shapes with one prefix could not be told apart, and a reader
//! must not pick one of them. The set is checked once, when it is built, and
//! the table that the readers look in is kept with it.

use std::collections::HashMap;

use crate::error::ShapeError;
use crate::shape::Shape;

/// The shapes that a server accepts, by the prefix in use. Build it once, at
/// start, and hand it to `select` and `read_batch`: no body is read with a wrong
/// set, because there is no wrong set to hand over.
#[derive(Debug, Clone)]
pub struct Served<'a> {
    table: HashMap<[u8; 8], &'a Shape>,
}

impl<'a> Served<'a> {
    /// Refuses two different shapes with one prefix. The same shape twice counts
    /// once, if it knows the same numbers of its open enums both times: the
    /// digest never sees them, and the last copy would silently win. By chance a pair comes up once in about 3.7 * 10^11 servers with
    /// 10,000 shapes each.
    pub fn new(shapes: &[&'a Shape]) -> Result<Served<'a>, ShapeError> {
        let mut table: HashMap<[u8; 8], &'a Shape> = HashMap::with_capacity(shapes.len());
        for s in shapes {
            match table.insert(s.prefix(), s) {
                Some(other) if other.digest() == s.digest() && !other.same_open_numbers(s) => {
                    return Err(ShapeError::ConflictingOpenNumbers {
                        key: s.key().to_owned(),
                    });
                }
                Some(other) if other.digest() != s.digest() => {
                    return Err(ShapeError::SharedPrefix {
                        first: other.key().to_owned(),
                        second: s.key().to_owned(),
                    });
                }
                _ => {}
            }
        }
        Ok(Served { table })
    }

    /// The shape that has this prefix.
    pub fn get(&self, prefix: &[u8; 8]) -> Option<&'a Shape> {
        self.table.get(prefix).copied()
    }
}

#[cfg(test)]
mod tests;
