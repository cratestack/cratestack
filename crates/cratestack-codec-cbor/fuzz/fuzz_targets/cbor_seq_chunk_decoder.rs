#![no_main]
//! Feeds arbitrary bytes to `CborSeqChunkDecoder`, split at an input-chosen
//! point, and checks it never panics and chunking never changes the result.
//! Run: `cargo +nightly fuzz run cbor_seq_chunk_decoder` from the crate dir.

use cratestack_codec_cbor::CborSeqChunkDecoder;
use libfuzzer_sys::fuzz_target;

fn feed(chunks: &[&[u8]]) -> Result<(Vec<Vec<u8>>, usize), ()> {
    let mut decoder = CborSeqChunkDecoder::new();
    let mut items = Vec::new();
    for chunk in chunks {
        items.extend(decoder.feed_chunk(chunk).map_err(|_| ())?);
    }
    Ok((items, decoder.pending_len()))
}

fuzz_target!(|data: &[u8]| {
    let Some((&split, input)) = data.split_first() else {
        return;
    };
    let at = usize::from(split) % (input.len() + 1);
    let whole = feed(&[input]);
    let split_run = feed(&[&input[..at], &input[at..]]);
    assert_eq!(whole, split_run, "chunking changed the result");
    if let Ok((items, pending)) = &whole {
        let total: usize = items.iter().map(Vec::len).sum::<usize>() + pending;
        assert_eq!(
            total,
            input.len(),
            "items plus pending must cover the input"
        );
    }
});
