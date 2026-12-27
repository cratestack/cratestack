//! The walk of a list, definite or not.

use cratestack_core::CratestackError;
use cratestack_core::compact::KeyNode;
use minicbor::Decoder;

use super::{Walk, at_break, fail};

impl Walk<'_> {
    pub(super) fn list(
        &mut self,
        d: &mut Decoder<'_>,
        inner: &KeyNode,
        out: &mut Vec<u8>,
        depth: usize,
    ) -> Result<(), CratestackError> {
        let len = d.array().map_err(fail)?;
        let mut head = minicbor::Encoder::new(&mut *out);
        match len {
            Some(n) => head.array(n).map(drop),
            None => head.begin_array().map(drop),
        }
        .map_err(fail)?;
        let mut seen = 0;
        while len.is_none_or(|n| seen < n) {
            if len.is_none() && at_break(d)? {
                break;
            }
            self.value(d, inner, out, depth + 1)?;
            seen += 1;
        }
        if len.is_none() {
            out.push(0xff);
        }
        Ok(())
    }
}
