# cratestack-codec-packed

The packed wire format: bodies that hold values and no names. The contract says
which value comes where, so no field name and no type mark travels. A
wire-shape digest says which contract a body was written for.

A schema with `transport rpc packed` or `transport rest packed` uses it: the
generated servers and the generated Rust client read and write
`application/vnd.cratestack.packed` through `cratestack-codec-cbor`, whose
`packed` module turns a packed body into the CBOR that a handler reads, and back.
This crate has no other crate of the workspace as a dependency. The generated
code does not use `read_batch` and `write_batch` yet: a batch is not packed.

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
claim that many: the reader then reserves memory before it has read anything
that is there. Measured, four bytes made a request take about 75 MB, and an
answer took about 252 MB. A server that does not need long lists for an
operation sets `request_values` for that operation alone, and passes the same
`Limits` to its writer for it:

```rust
use cratestack_codec_packed::Limits;

// One operation that takes at most 10,000 values in a request.
let limits = Limits::default().with_request_values(10_000);
assert_eq!(limits.request_values(), 10_000);
// The depth is cut to 128: with more, a small body could overflow the stack.
assert_eq!(Limits::default().with_depth(1_000_000).depth(), 128);
```

**A batch has one `Limits` for all its groups**, because it is one message. So
a low `request_values` that you set for one operation does not hold inside a
batch: its calls are read with the limits that `read_batch` was given. A server
can give a batch the lowest `request_values` of the operations it serves, or
give it the highest and then check each group against the limit of its own
operation (the number of its calls, and the values in them) before it runs a
call.

`Limits` is made with `Limits::default()` and its `with_*` methods
(`request_values`, `answer_values`, `block_values`, `depth`, `calls`).

## What a shape holds, and what a value is

A value stands by position, like the bytes: no name travels, so a struct is the
list of its fields in the order of the shape. The nodes of a shape and the
values that go with them:

| Node of the shape | What it is | Value |
|---|---|---|
| `"Int"`, `"String"`, `"Uuid"`, ... and `["Int",16]`, `["Vector",3]` | a scalar, or one with a size | `Int`, `Text`, `Uuid`, `Vector`, ... |
| `["opt",n]` | an optional | `Null` when absent, else the value of `n` |
| `["list",n]` | a list | `List` |
| `["patch",n]` | a field of an update | `Untouched` when the field is left alone; for `["patch",["opt",n]]` also `Null` for a field that is cleared |
| `["apart",n]` | `n`, which is never shared between rows; it stands only outermost, around a whole field or the whole answer | the value of `n` |
| `["struct",i]`, `["model",i]` | struct number `i`, or a row of a model | `Struct`: the fields in order, then the included relations |
| `["one",i]`, `["many",i]` | a relation to one row, or to many, among the relations of a struct | `Struct` or `Null`, `List` |
| `["enum",[...]]` | a closed enum, with or without numbers | `Place(p)`: the place `p` in the sorted list of the shape, from 0 |
| `["enum","open"]` | an open enum, whose numbers the digest does not name | `Number(n)`: the number itself; a server that knows its numbers (`with_open_numbers`) answers 422 for another |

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
// `procedure f(count: Int, name: String)` must be signed; `procedure g()` need not be.
let f = Shape::from_canonical(
    r#"{"key":"POST /$procs/f","kind":"unary","request":["struct",0],"response":"Boolean","selectable":false,"structs":[[[["count","Int"],["name","String"]],[]]]}"#,
)?;
let g = Shape::from_canonical(
    r#"{"key":"POST /$procs/g","kind":"unary","request":["struct",0],"response":"Boolean","selectable":false,"structs":[[[],[]]]}"#,
)?;
// Built once, at start; it refuses a wrong set.
let served = Served::new([f.clone(), g.clone()])?;
let limits = Limits::default();
// The server's own list of what must be signed. `&|_| false` would mean that nothing
// must be, and no request would ever be answered with a 401.
let must_sign = |shape: &Shape| shape.key() == "POST /$procs/f";

let call_f = |count| Call {
    input: Value::Struct(vec![Value::Int(count), Value::Text("Ada".into())]),
    key: None, // or an idempotency key
};
let calls_f = [call_f(1), call_f(2)];
let calls_g = [Call { input: Value::Struct(vec![]), key: None }, Call { input: Value::Struct(vec![]), key: None }];
let with_f = write_batch(&[(&f, &calls_f)], &limits)?;
let only_g = write_batch(&[(&g, &calls_g)], &limits)?;

// The header of a batch is made by the crate and checked by it.
check_batch_header(Some(&batch_header_value()))?;

// A batch with `f` and no checked signature is refused with a 401, and nothing runs.
let refused = read_batch(&served, &with_f, Signature::Missing, &must_sign, &limits).unwrap_err();
assert_eq!(refused.status, 401);
// A batch of `g` alone needs none.
assert!(read_batch(&served, &only_g, Signature::Missing, &must_sign, &limits).is_ok());
// `Verified` is only for a request whose signature was checked before this call.
let groups = read_batch(&served, &with_f, Signature::Verified, &must_sign, &limits)?;
assert_eq!(groups[0].calls.len(), 2);
# Ok(())
# }
```

`Signature::Verified` says that the layer above has already checked the signature
of this request; if it has not, pass `Signature::Missing`. `must_sign` is the
server's own answer to "must this operation be signed?", and the crate cannot know
it: copy the line that builds it and not an empty one.

## Tests

`tests/vectors/vectors.json` holds the examples, shapes and refusals that every
implementation must pass; they are public and `cargo test` runs them.

`tools/differential.py` compares the reader with a reference implementation in
Python on random and mutated bodies. **The written specification of the format
and that reference codec are not public yet, so nobody outside the project can
run this script today.** It is here so that it can be run once they are. It is
not part of `cargo test`.
