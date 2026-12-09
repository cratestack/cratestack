# Known limits

What to know about CrateStack's maturity before you adopt it.

## Project status

**CrateStack is pre-1.0.** The public crates version together and minor releases
can break. Known limits worth knowing before you adopt it:

- `db = Postgres` is the only sqlx backend today. The parser is wired so adding
  others is non-breaking at existing call sites.
- Generated routers negotiate the response codec per request from `Accept`
  (a `CodecSet` serves CBOR and JSON side by side; a single configured codec
  is also supported), and `@stream` procedures answer as `application/cbor-seq`.
- The embedded backend does not enforce `@@allow` / `@@deny`. This is a design
  decision, not a gap — see above.
- Exact typed non-Rust client generation across arbitrary projection shapes is
  still stabilizing.
- Runtime custom-field resolution beyond the generated trait metadata isn't
  supported.

Ecosystem-wide breaking changes are documented in [`CHANGELOG.md`](../CHANGELOG.md).
What's shipped, what's being built, and what's been ruled out is in
[`ROADMAP.md`](../ROADMAP.md).

## Related

- [Introduction and goals](architecture/01-introduction-and-goals.md)
- [What a schema generates](generated-surface.md)
- [Domain errors](domain-errors.md): the limits of an application's own error body
