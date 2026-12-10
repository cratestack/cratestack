#!/usr/bin/env python3
"""Seed the cbor_seq_chunk_decoder corpus from conformance/cbor-seq/*.json.

Each fuzz input is one split-selector byte followed by the stream (see the
target). Every vector is written whole (selector 0), split in half, and split
at the first byte, so the seeds already exercise the chunk boundary.

Usage (from crates/cratestack-codec-cbor): python3 -I fuzz/seed-corpus.py
"""
import json
import pathlib

here = pathlib.Path(__file__).resolve().parent
vectors = here.parent.parent.parent / "conformance" / "cbor-seq"
out = here / "corpus" / "cbor_seq_chunk_decoder"
out.mkdir(parents=True, exist_ok=True)

count = 0
for path in sorted(vectors.glob("*.json")):
    stream = bytes.fromhex(json.loads(path.read_text())["input"])
    for label, selector in (("whole", 0), ("half", len(stream) // 2), ("one", 1)):
        (out / f"{path.stem}.{label}").write_bytes(bytes([selector % 256]) + stream)
        count += 1
print(f"wrote {count} seeds to {out}")
