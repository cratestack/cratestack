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
- `Served`: the shapes a server serves, built once. It refuses two different
  shapes with one prefix, and one shape given twice with other numbers of its
  open enums. It owns its shapes and has no lifetime, so it can stand in the
  state of a server. `select_shape` and `read_batch` take it.
- `read_request`, `read_answer`, `read_block` and `write_request`,
  `write_answer`, `write_block`: one body for one shape. Every value has one
  spelling, so the reader refuses all others, and whatever the reader accepts
  the writer writes again byte for byte.
- `read_batch`, `write_batch`, `read_batch_answer`, `write_batch_answer`: many
  calls in one body. `read_batch` takes a `Signature`, `Verified` or `Missing`,
  and answers 401 for an operation that must be signed when it is `Missing`.
  `batch_header_value()` is the text of `Cratestack-Contract` for a batch.

It reads no `.cstack` and no HTTP: the shape comes from its canonical text, and
status codes are values of `Refused` for the layer above to send. Signed
streams, idempotency, `@length` and `@items` belong to that layer.

## Limits

Every read and write function takes a `Limits`. A few bits can stand for many
values, so the reader counts values and not only bytes, and refuses before it
reserves memory; the writer takes values from the same budget, so it refuses
what a reader with the same limits would refuse.

**The default budget lets a few bytes claim much memory.** A request may stand
for 1,048,576 values and an answer for 4,194,304, and a body of four bytes can
claim that many: the reader then reserves tens of megabytes before it has read
anything that is there. A server that does not need long lists for an operation
sets `request_values` for that operation alone, and passes the same `Limits` to
its writer for it:

```rust
use cratestack_codec_packed::Limits;

// One operation that takes at most 10,000 values in a request.
let limits = Limits::default().with_request_values(10_000);
assert_eq!(limits.request_values(), 10_000);
// The depth is cut to 128: with more, a small body could overflow the stack.
assert_eq!(Limits::default().with_depth(1_000_000).depth(), 128);
```

`Limits` is made with `Limits::default()` and its `with_*` methods
(`request_values`, `answer_values`, `block_values`, `depth`, `calls`).

## A request

```rust
use cratestack_codec_packed::{Limits, Shape, Value, read_request, write_request};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
// `procedure f(count: Int, name: String): Boolean`, as its canonical text.
let shape = Shape::from_canonical(
    r#"{"key":"POST /$procs/f","kind":"unary","request":["struct",0],"response":"Boolean","selectable":false,"structs":[[[["count","Int"],["name","String"]],[]]]}"#,
)?;
let limits = Limits::default();

let request = Value::Struct(vec![Value::Int(5), Value::Text("Ada".into())]);
let body = write_request(&shape, &request, &limits)?;
assert_eq!(body, [0x0a, 0x03, b'A', b'd', b'a']); // 5, then the length 3 and the text
assert_eq!(read_request(&shape, &body, &limits)?, request);

// The header that names the shape.
let header = cratestack_codec_packed::header_value(shape.prefix());
assert_eq!(header.len(), 11);
# Ok(())
# }
```

## An answer

```rust
use cratestack_codec_packed::{Limits, Shape, Value, read_answer, write_answer};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
// `procedure rows(): Row[]` with `type Row { id Int  name String }`.
let shape = Shape::from_canonical(
    r#"{"key":"POST /$procs/rows","kind":"sequence","request":["struct",0],"response":["list",["struct",1]],"selectable":false,"structs":[[[],[]],[[["id","Int"],["name","String"]],[]]]}"#,
)?;
let limits = Limits::default();

let row = |id, name: &str| Value::Struct(vec![Value::Int(id), Value::Text(name.into())]);
let rows = Value::List(vec![row(1, "a"), row(2, "b")]);
let body = write_answer(&shape, None, &rows, &limits)?;
// The answer and the selection that it was cut down to (none here).
let (selection, read) = read_answer(&shape, &body, &limits)?;
assert_eq!((selection, read), (None, rows));
# Ok(())
# }
```

## A batch

```rust
use cratestack_codec_packed::{
    Call, Limits, Served, Shape, Signature, Value, batch_header_value, check_batch_header,
    read_batch, write_batch,
};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let shape = Shape::from_canonical(
    r#"{"key":"POST /$procs/f","kind":"unary","request":["struct",0],"response":"Boolean","selectable":false,"structs":[[[["count","Int"],["name","String"]],[]]]}"#,
)?;
// Built once, at start; it refuses a wrong set.
let served = Served::new([shape.clone()])?;
let limits = Limits::default();

let call = |count| Call {
    input: Value::Struct(vec![Value::Int(count), Value::Text("Ada".into())]),
    key: None, // or an idempotency key
};
let calls = [call(1), call(2)];
let body = write_batch(&[(&shape, &calls)], &limits)?;

// The header of a batch is made by the crate and checked by it.
check_batch_header(Some(&batch_header_value()))?;
let groups = read_batch(&served, &body, Signature::Verified, &|_| false, &limits)?;
assert_eq!(groups.len(), 1);
assert_eq!(groups[0].calls.len(), 2);
# Ok(())
# }
```

## Tests

`tests/vectors/vectors.json` holds the examples, shapes and refusals that every
implementation must pass. `tools/differential.py` compares the reader with the
reference implementation in Python on random and mutated bodies. A person runs
it; it is not part of `cargo test`.
