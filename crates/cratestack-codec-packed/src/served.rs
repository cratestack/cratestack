//! The set of shapes a server serves. A header names a shape by its prefix, so
//! two different shapes with one prefix could not be told apart, and a reader
//! must not pick one of them.

use std::collections::HashMap;

use crate::error::{Refused, ShapeError};
use crate::shape::Shape;

/// Checks a set of served shapes once, when it is built, before any call. The
/// same shape twice counts once. By chance a pair comes up once in about
/// 3.7 * 10^11 servers with 10,000 shapes each.
pub fn check_served(served: &[&Shape]) -> Result<(), ShapeError> {
    let mut by_prefix: HashMap<[u8; 8], &Shape> = HashMap::with_capacity(served.len());
    for s in served {
        match by_prefix.insert(s.prefix(), s) {
            Some(other) if other.digest() != s.digest() => {
                return Err(ShapeError::SharedPrefix {
                    first: other.key().to_owned(),
                    second: s.key().to_owned(),
                });
            }
            _ => {}
        }
    }
    Ok(())
}

/// What `select` and `read_batch` do first, so that no body is read with a
/// set that holds two shapes with one prefix, whatever the caller did.
pub(crate) fn ensure(served: &[&Shape]) -> Result<(), Refused> {
    check_served(served).map_err(|e| Refused::internal(e.to_string()))
}

#[cfg(test)]
mod tests;
