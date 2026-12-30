# How the contract digests and the compatible-contract lock work

`cratestack contract` digests each operation's wire shape, and a lock file lets a server keep accepting older clients. This page is the reference for the command group. Install the CLI from [the `cratestack-cli` README](../crates/cratestack-cli/README.md).

## `contract` — per-op contract digests and the compatible-contract lock

```bash
cratestack contract digest --schema schemas/catalog.cstack [--json]
cratestack contract print --schema schemas/catalog.cstack --op procedure.ping
cratestack contract shape --schema schemas/catalog.cstack [--op procedure.ping] [--json]
cratestack contract lock  --schema schemas/catalog.cstack --lock schemas/catalog.contracts.lock --note "store 1.4.7"
cratestack contract check --schema schemas/catalog.cstack --lock schemas/catalog.contracts.lock [--json]
cratestack contract prune --lock schemas/catalog.contracts.lock (--op KEY | --before YYYY-MM-DD | --keep N | --generation HEX)
```

`digest` prints one SHA-256 per op (keyed by the RPC `op_id`, or
`"<METHOD> <route>"` on REST) plus the client contract digest. An op's digest
moves only when that op's wire shape moves: policies, indexes, SQL bodies,
validators, the `auth` block, `@server_only` fields, other ops and new
declarations leave it alone. `print` shows the canonical JSON the digest is
taken over, for "why did this op's digest move". `--op` takes the same key
`digest` prints; a miss lists the known keys. Both are read-only.

`shape` prints the *wire shape* of each op, the other fingerprint that a packed
body is read by: one SHA-256 per op, or with `--op` the canonical text it is taken
over (`--json` gives `key`, `digest` and `shape`). The op contract leaves out
permissions, limits and indexes too, and sorts the fields by name too. The shape
differs from it by writing out what the contract leaves to Rust types (the fields of
`Page` and `PageInput`, and the inputs of the RPC get, list, update and subscribe),
by saying whether an enum is open and which version of the encoding it is, and by
leaving out the names of types. An unknown `--op`, or an op whose shape cannot be
made (a model with a composite key has none yet), exits 2. A listing says in a line
why such an op has none and still exits 0; the note that counts them goes to stderr,
so that a script can read the listing from stdout. It is read-only.

`@no_share` and `@@no_share` show in the shape. A field of a model,
a type or a mixin, a procedure (also a mutation or a subscription procedure) and a
model may carry them, and the shape then writes an `apart` node around the field,
relation or answer, or around every field and relation of the model. A packed answer
writes equal rows once and points at them; what stands in an `apart` node is never
shared like that. They change no other body, and no check, policy or validator runs
differently. They move the shape digest, so adding or removing one is visible in
`shape` and starts a new packed form (see "Packed bodies" below). They also move the schema's own digest
(`SCHEMA_SHA256`, taken over the whole schema, attributes included), as any schema edit
does, with identical SQL: an existing embedded store built before the edit is refused by
`bootstrap`, and `bootstrap_or_reset` empties it. They do not move the op contract digest,
which `digest` and the lock use, so clients that are locked today are not cut off.
The parser refuses them where no shape holds them (a view, an auth block, a query)
and on a `@server_only` field, which is on no wire. A `@computed` field refuses it for now (put `@@no_share` on the model or `@no_share` on the
procedure). A field of a type that no
operation uses is accepted and shows in no shape yet.

`@share` (on a procedure) and `@@share` (on a model) are the other answer. They change no byte, and they move the schema's own digest but no op contract digest and no shape. In a schema with `transport rpc packed`, `cratestack check` asks every operation whose answer holds a list (as the shape of that answer says: `contract shape`) to say one of the two, and names all that do not. Both on one operation are refused always, and a field's `@no_share` wins over its model's `@@share`.

### Packed bodies and the lock

A packed client names the shape it was built with, by the first 8 bytes of the
shape's digest. So `contract lock` also records the shape text of each op when the
schema switches packed on, and the server reads and answers packed for every shape
of an accepted generation. A generation that was locked before the switch, or by an
older CrateStack, holds no shapes: run `contract lock` again after the switch. A
shape the server does not know is a `426`, and the client falls back to nothing: it
was built against a contract that is pruned or was never locked. `contract check`
fails when the current shapes are not in the lock.

A server can keep accepting the contract an installed client was built
against, while it stays wire-compatible with the current one: pass
`contracts = "catalog.contracts.lock"` to `include_server_schema!`, and the
generated `ACCEPTED_CONTRACTS` lists, per op, the current digest then the
locked ones (newest first). `lock` records the current contracts as a
generation (creating the file; idempotent; run it before shipping a client
build; it refuses while the current contract breaks a locked one, and `--date`
is a real `YYYY-MM-DD` date, today in UTC when omitted). `check` is the CI
gate: exit 1 if the current contract is not a locked generation, or breaks a
locked one (the op and the reason are printed; `--json` gives `{ok,
client_contract, locked, incompatible: [{op, digest, reasons}]}`). Exit codes
for the whole group: 0 ok, 1 a failed verdict, 2 a tool error (an unreadable
schema or lock, a bad date or flag value); with `--json`, `check` prints one
JSON document on every path, a tool error being `{ok: false, error,
client_contract, locked: false, incompatible: []}` (`client_contract` is `null`
when the schema did not parse). An incompatible locked entry is also
a compile error in the server crate. `prune` drops history: `--op` stops
accepting older clients of one op (the deliberate way to ship a breaking
change to it: those clients get the unsigned `426` for that op only),
`--before` (a real date, compared as a date) / `--keep` / `--generation` drop
whole generations; a stored
contract no generation references any more goes with them. A missing or
hand-edited lock is an error, never a pass (cratestack#1123).

A `String` may become a `Uuid` or a `DateTime` (same arity, on an argument, a return type or a field of a `type`) without losing the clients that are locked: `check` accepts it. Lock the contract with `String` first, then change the type, then lock again. A CBOR client whose `Cratestack-Contract` names the older contract still gets the hyphenated text of a `Uuid`, and one that sends no such header gets 16 bytes. The change stays breaking on a `model` or a `view`.

A `String` may become an enum without numbers under the same rules. Its values travel as their names, so an older client goes on reading and sending text, in every encoding. A text that the enum does not have is refused with a 400, so list every value that older clients send. An enum with numbers (`open = 1`) stays breaking, because the numbers are no text.

## Related

- [`cratestack-cli` README](../crates/cratestack-cli/README.md)
- [Glossary](architecture/12-glossary.md): contract digest
