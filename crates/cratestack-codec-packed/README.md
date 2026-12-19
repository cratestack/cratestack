# cratestack-codec-packed

The packed wire format: bodies that hold values and no names. The contract says
which value comes where, so no field name and no type mark travels. A
wire-shape digest says which contract a body was written for.

**This crate is not in use.** Nothing depends on it, it is not published
(`publish = false`), and no request is read or written with it yet. It stands
alone, with no other crate of the workspace as a dependency, so it can land and
change without touching anyone.

## What it holds

- `Shape`: the canonical shape text of one operation, read from the text and
  written back byte for byte, with its digest (SHA-256 over a domain and the
  text) and the 8-byte prefix that `Cratestack-Contract` carries.
- `read_request`, `read_answer`, `read_block` and `write_request`,
  `write_answer`, `write_block`: one body for one shape. Every value has one
  spelling, so the reader refuses all others, and whatever the reader accepts
  the writer writes again byte for byte.
- `read_batch`, `write_batch`, `read_batch_answer`, `write_batch_answer`: many
  calls in one body.
- `Limits`: the budget of values a message may stand for, and the depth. A few
  bits can stand for many values, so the reader counts values and not only
  bytes, and refuses before it reserves memory.

It reads no `.cstack` and no HTTP: the shape comes from its canonical text, and
status codes are values of `Refused` for the layer above to send. Signed
streams, idempotency, `@length` and `@items` belong to that layer.

## Tests

`tests/vectors/vectors.json` holds the examples, shapes and refusals that every
implementation must pass. `tools/differential.py` compares the reader with the
reference implementation in Python on random and mutated bodies. A person runs
it; it is not part of `cargo test`.
