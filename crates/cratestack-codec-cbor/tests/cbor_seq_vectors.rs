//! Runs the shared `conformance/cbor-seq/*.json` vectors (also run by the
//! TypeScript scanner's `cbor-seq-vectors.test.ts`) through
//! `CborSeqChunkDecoder`. Format: `conformance/cbor-seq/README.md`.

use std::path::PathBuf;

use cratestack_codec_cbor::CborSeqChunkDecoder;
use cratestack_core::rpc::StreamFrameKind;
use serde_json::Value;

/// Vectors every framer must carry; a deleted file fails the suite.
const REQUIRED: &[&str] = &[
    "empty-stream",
    "tag-48900-terminal",
    "tag-48900-mid-stream",
    "truncated-final-item",
    "cose-sign1-item",
    "cose-sign1-wrapping-48900",
    "tag-48901-checkpoint",
    "cose-sign1-wrapping-48901",
    "tag-48901-nested-in-array",
    "tag-48901-then-48900",
];

fn from_hex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "odd hex length: {text}");
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).expect("hex"))
        .collect()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn load_vectors() -> Vec<Value> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../conformance/cbor-seq");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .map(|entry| entry.expect("dir entry").path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|p| serde_json::from_slice(&std::fs::read(p).expect("read vector")).expect("json"))
        .collect()
}

/// Feeds `chunks`; `Err(())` on a framing error, else items and pending length.
type Framed = Vec<(StreamFrameKind, Vec<u8>)>;

fn run(chunks: &[&[u8]]) -> Result<(Framed, usize), ()> {
    let mut decoder = CborSeqChunkDecoder::new();
    let mut items = Vec::new();
    for chunk in chunks {
        items.extend(decoder.feed_frames(chunk).map_err(|_| ())?);
    }
    Ok((items, decoder.pending_len()))
}

fn kind(kind: StreamFrameKind) -> &'static str {
    match kind {
        StreamFrameKind::Item => "output",
        StreamFrameKind::Error => "error",
        StreamFrameKind::Checkpoint => "checkpoint",
    }
}

fn chunkings(input: &[u8]) -> Vec<Vec<&[u8]>> {
    let mut out: Vec<Vec<&[u8]>> = vec![vec![input]];
    for at in 0..=input.len() {
        out.push(vec![&input[..at], &input[at..]]);
    }
    out.push(input.chunks(1).collect());
    out
}

#[test]
fn loads_the_required_vectors() {
    let names: Vec<String> = load_vectors()
        .iter()
        .map(|v| v["name"].as_str().expect("name").to_owned())
        .collect();
    for required in REQUIRED {
        assert!(
            names.iter().any(|n| n == required),
            "missing vector {required}"
        );
    }
}

#[test]
fn every_vector_decodes_identically_whole_bytewise_and_split_everywhere() {
    let vectors = load_vectors();
    assert!(vectors.len() >= REQUIRED.len());
    let mut runs = 0;
    for vector in &vectors {
        let name = vector["name"].as_str().expect("name");
        let input = from_hex(vector["input"].as_str().expect("input"));
        for chunks in chunkings(&input) {
            runs += 1;
            let result = run(&chunks);
            if vector.get("error").is_some() {
                assert!(result.is_err(), "{name}: expected a framing error");
                continue;
            }
            let (items, pending) = result.unwrap_or_else(|()| panic!("{name}: framing error"));
            let want_items: Vec<&str> = vector["items"]
                .as_array()
                .expect("items")
                .iter()
                .map(|v| v.as_str().expect("item"))
                .collect();
            let got_items: Vec<String> = items.iter().map(|(_, i)| to_hex(i)).collect();
            assert_eq!(got_items, want_items, "{name}: items");
            let want_pending = vector["pending"].as_str().unwrap_or("").len() / 2;
            assert_eq!(pending, want_pending, "{name}: pending");
            let want_kinds: Vec<&str> = vector["kinds"]
                .as_array()
                .expect("kinds")
                .iter()
                .map(|v| v.as_str().expect("kind"))
                .collect();
            let got_kinds: Vec<&str> = items.iter().map(|(k, _)| kind(*k)).collect();
            assert_eq!(got_kinds, want_kinds, "{name}: kinds");
        }
    }
    assert!(runs > vectors.len(), "runner did not exercise any splits");
}
