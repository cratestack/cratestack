//! The set of shapes a server serves. A header names a shape by its prefix, so
//! two different shapes with one prefix could not be told apart, and a reader
//! must not pick one of them. The set is checked once, when it is built, and
//! the table that the readers look in is kept with it.

use std::collections::HashMap;
use std::sync::Arc;

use crate::error::ShapeError;
use crate::shape::Shape;

#[derive(Debug)]
struct Inner {
    shapes: Vec<Shape>,
    table: HashMap<[u8; 8], usize>,
}

/// The shapes that a server accepts, by the prefix in use. Build it once, at
/// start, and hand it to `select_shape` and `read_batch`: no body is read with a
/// wrong set, because there is no wrong set to hand over.
///
/// It owns its shapes and is cheap to clone (the clones share them), so it can
/// stand in the state of a server without a lifetime.
#[derive(Debug, Clone)]
pub struct Served {
    inner: Arc<Inner>,
}

impl Served {
    /// Refuses two different shapes with one prefix. The same shape twice counts
    /// once, if it knows the same numbers of its open enums both times: the
    /// digest never sees them, and the last copy would silently win. By chance a
    /// pair with one prefix comes up once in about 3.7 * 10^11 servers with
    /// 10,000 shapes each.
    pub fn new(shapes: impl IntoIterator<Item = Shape>) -> Result<Served, ShapeError> {
        let mut kept: Vec<Shape> = Vec::new();
        let mut table: HashMap<[u8; 8], usize> = HashMap::new();
        for s in shapes {
            let Some(&at) = table.get(&s.prefix()) else {
                table.insert(s.prefix(), kept.len());
                kept.push(s);
                continue;
            };
            let other = &kept[at];
            if other.digest() != s.digest() {
                return Err(ShapeError::SharedPrefix {
                    first: other.key().to_owned(),
                    second: s.key().to_owned(),
                });
            }
            if !other.same_open_numbers(&s) {
                return Err(ShapeError::ConflictingOpenNumbers {
                    key: s.key().to_owned(),
                });
            }
        }
        Ok(Served {
            inner: Arc::new(Inner {
                shapes: kept,
                table,
            }),
        })
    }

    /// The shape that has this prefix.
    pub fn get(&self, prefix: &[u8; 8]) -> Option<&Shape> {
        self.inner
            .table
            .get(prefix)
            .map(|at| &self.inner.shapes[*at])
    }

    /// Every shape of the set, once, in the order they were given.
    pub fn shapes(&self) -> &[Shape] {
        &self.inner.shapes
    }
}

#[cfg(test)]
mod tests;
