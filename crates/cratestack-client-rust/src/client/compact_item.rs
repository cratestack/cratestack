//! One item of a compact sequence, turned back into a named one.

use std::sync::Arc;

use cratestack_codec_cbor::compact::cbor_from_compact;
use cratestack_core::CratestackError;
use cratestack_core::compact::Direction;

use super::compact::CompactClient;

/// Tag of the in-band stream error item; never rewritten.
const STREAM_ERROR_TAG: u64 = 48900;

/// Turns one compact sequence item back into a named one.
#[derive(Clone)]
pub(crate) struct ItemTranscoder {
    pub(super) state: Arc<CompactClient>,
    pub(super) index: usize,
}

impl ItemTranscoder {
    pub(crate) fn item(&self, item: &[u8]) -> Result<Vec<u8>, CratestackError> {
        if is_stream_error(item) {
            return Ok(item.to_vec());
        }
        let node = self.state.node(self.index, Direction::Response);
        cbor_from_compact(&self.state.tables, node, item)
    }
}

fn is_stream_error(item: &[u8]) -> bool {
    let mut decoder = minicbor::Decoder::new(item);
    matches!(decoder.datatype(), Ok(minicbor::data::Type::Tag))
        && decoder
            .tag()
            .is_ok_and(|tag| tag.as_u64() == STREAM_ERROR_TAG)
}
