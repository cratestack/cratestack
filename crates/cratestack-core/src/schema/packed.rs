//! The packed switch and its refusal (`transport rpc packed`).
//!
//! The parser and `cratestack check` know the switch, so a schema can be
//! prepared and checked. Nothing serves packed yet, so everything that would
//! serve it or call it (the three include macros, the client and mock
//! generators) refuses a schema that has it, with this one sentence;
//! otherwise somebody would switch it on and believe that it works. The
//! refusal goes when the serving slice lands.

use super::Schema;

/// What a macro or generator says to a schema that switches packed on.
pub const PACKED_NOT_SERVED: &str = "packed is not served by this version yet: remove `packed` from the `transport` line (`cratestack check` still reads it)";

impl Schema {
    /// `Err` with [`PACKED_NOT_SERVED`] when the schema switches packed on.
    pub fn refuse_packed(&self) -> Result<(), &'static str> {
        if self.packed {
            Err(PACKED_NOT_SERVED)
        } else {
            Ok(())
        }
    }
}
