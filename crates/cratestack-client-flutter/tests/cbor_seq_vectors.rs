//! Runs the shared `conformance/cbor-seq/*.json` vectors (also run by the
//! Rust codec, TypeScript and Dart framers) through
//! `FlutterCborSeqDecoder`. Format: `conformance/cbor-seq/README.md`.

use std::path::PathBuf;

use cratestack_client_flutter::{FlutterCborSeqDecoder, FlutterStreamFrameKind};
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

/// Items as (kind name, hex) and the pending length; `Err(())` on a framing error.
type Framed = (Vec<(&'static str, String)>, usize);

fn run(chunks: &[&[u8]]) -> Result<Framed, ()> {
    let decoder = FlutterCborSeqDecoder::new();
    let mut items = Vec::new();
    for chunk in chunks {
        for frame in decoder.feed_frames(chunk.to_vec()).map_err(|_| ())? {
            let kind = match frame.kind {
                FlutterStreamFrameKind::Item => "output",
                FlutterStreamFrameKind::Error => "error",
                FlutterStreamFrameKind::Checkpoint => "checkpoint",
            };
            items.push((kind, to_hex(&frame.bytes)));
        }
    }
    Ok((items, decoder.pending_len()))
}

/// What the unsigned `feed` does with the same chunks: the items, or the
/// refusal of a checkpoint (or of malformed input).
fn run_unsigned(chunks: &[&[u8]]) -> Result<Vec<String>, String> {
    let decoder = FlutterCborSeqDecoder::new();
    let mut items = Vec::new();
    for chunk in chunks {
        let out = decoder.feed(chunk.to_vec()).map_err(|e| e.message)?;
        items.extend(out.iter().map(|item| to_hex(item)));
    }
    Ok(items)
}

fn chunkings(input: &[u8]) -> Vec<Vec<&[u8]>> {
    let mut out: Vec<Vec<&[u8]>> = vec![vec![input]];
    for at in 0..=input.len() {
        out.push(vec![&input[..at], &input[at..]]);
    }
    out.push(input.chunks(1).collect());
    out
}

fn strings(vector: &Value, field: &str) -> Vec<String> {
    vector[field]
        .as_array()
        .unwrap_or_else(|| panic!("{field}"))
        .iter()
        .map(|v| v.as_str().expect("string").to_owned())
        .collect()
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
fn every_vector_frames_identically_whole_bytewise_and_split_everywhere() {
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
                assert!(run_unsigned(&chunks).is_err(), "{name}: feed must fail too");
                continue;
            }
            let (items, pending) = result.unwrap_or_else(|()| panic!("{name}: framing error"));
            let got_items: Vec<String> = items.iter().map(|(_, hex)| hex.clone()).collect();
            assert_eq!(got_items, strings(vector, "items"), "{name}: items");
            let got_kinds: Vec<&str> = items.iter().map(|(kind, _)| *kind).collect();
            assert_eq!(got_kinds, strings(vector, "kinds"), "{name}: kinds");
            let want_pending = vector["pending"].as_str().unwrap_or("").len() / 2;
            assert_eq!(pending, want_pending, "{name}: pending");
        }
    }
    assert!(runs > vectors.len(), "runner did not exercise any splits");
}

#[test]
fn the_unsigned_feed_returns_items_and_refuses_a_checkpoint() {
    let mut refused = 0;
    for vector in &load_vectors() {
        if vector.get("error").is_some() {
            continue;
        }
        let name = vector["name"].as_str().expect("name");
        let input = from_hex(vector["input"].as_str().expect("input"));
        let has_checkpoint = strings(vector, "kinds").iter().any(|k| k == "checkpoint");
        for chunks in chunkings(&input) {
            match run_unsigned(&chunks) {
                Ok(items) => {
                    assert!(
                        !has_checkpoint,
                        "{name}: a checkpoint reached feed as an item"
                    );
                    assert_eq!(items, strings(vector, "items"), "{name}: items");
                }
                Err(message) => {
                    assert!(has_checkpoint, "{name}: unexpected refusal: {message}");
                    assert!(message.contains("48901"), "{name}: {message}");
                    refused += 1;
                }
            }
        }
    }
    assert!(refused > 0, "no vector exercised the checkpoint refusal");
}
