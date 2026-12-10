# cbor-seq fuzzing

`cbor_seq_chunk_decoder` feeds arbitrary bytes to `CborSeqChunkDecoder`
(story #1024): whole, split at one point and one byte at a time must agree on
the framed items, their `feed_frames` kinds and the buffered remainder, and a
kind must follow the leading tag (18 is an item, 48900 an error, 48901 a
checkpoint). Input layout: one split-selector byte, then the stream.

Needs a nightly toolchain and `cargo install cargo-fuzz`. From
`crates/cratestack-codec-cbor`:

```sh
python3 -I fuzz/seed-corpus.py        # corpus/ from conformance/cbor-seq/*.json (gitignored)
cargo +nightly fuzz run cbor_seq_chunk_decoder -- \
  -dict=fuzz/cbor_seq.dict -max_total_time=300
```

`cbor_seq.dict` holds the tag 18, 48900 and 48901 heads, the 48899 and 48902
lookalikes and the common item heads. A crash is saved under
`fuzz/artifacts/`; minimise it with `cargo +nightly fuzz tmin`, then add a
regression test to the normal suite. CI does not run fuzzing.
