#![no_main]
//! Feeds arbitrary bytes to `CborSeqChunkDecoder`, whole, split at an
//! input-chosen point and one byte at a time, and checks it never panics,
//! chunking never changes the framed items, their `feed_frames` kinds or the
//! buffered remainder, and the kinds follow the leading tag (18 is an item,
//! 48900 an error, 48901 a checkpoint).
//! Run: see `fuzz/README.md`.

use cratestack_codec_cbor::CborSeqChunkDecoder;
use cratestack_core::rpc::StreamFrameKind;
use libfuzzer_sys::fuzz_target;

type Run = Result<(Vec<(StreamFrameKind, Vec<u8>)>, usize), ()>;

fn feed(chunks: &[&[u8]]) -> Run {
    let mut decoder = CborSeqChunkDecoder::new();
    let mut frames = Vec::new();
    for chunk in chunks {
        frames.extend(decoder.feed_frames(chunk).map_err(|_| ())?);
    }
    Ok((frames, decoder.pending_len()))
}

fn expected_kind(frame: &[u8]) -> StreamFrameKind {
    match frame {
        [0xd9, 0xbf, 0x04, ..] => StreamFrameKind::Error,
        [0xd9, 0xbf, 0x05, ..] => StreamFrameKind::Checkpoint,
        _ => StreamFrameKind::Item,
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((&split, input)) = data.split_first() else {
        return;
    };
    let at = usize::from(split) % (input.len() + 1);
    let whole = feed(&[input]);
    let split_run = feed(&[&input[..at], &input[at..]]);
    assert_eq!(whole, split_run, "chunking changed the result");
    let bytewise: Vec<&[u8]> = input.chunks(1).collect();
    assert_eq!(
        whole,
        feed(&bytewise),
        "byte-wise feeding changed the result"
    );
    if let Ok((frames, pending)) = &whole {
        let total: usize = frames.iter().map(|(_, f)| f.len()).sum::<usize>() + pending;
        assert_eq!(
            total,
            input.len(),
            "items plus pending must cover the input"
        );
        for (kind, frame) in frames {
            assert_eq!(
                *kind,
                expected_kind(frame),
                "kind disagrees with the leading tag"
            );
        }
    }
});
