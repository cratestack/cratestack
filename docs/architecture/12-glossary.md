# 12. Glossary

The terms the CrateStack docs use, one meaning each.

| Term | Meaning | More |
|---|---|---|
| Schema | A `.cstack` file that declares models, procedures, views and access policies. | [What a schema generates](../generated-surface.md) |
| Entry macro | One of `include_server_schema!`, `include_embedded_schema!` or `include_client_schema!`. It reads a schema at compile time and generates code for one role. | [How the facades work](../facades.md) |
| Role | What a consuming crate is: a server, an embedded store or a client. Each role has its entry macro. | [How the facades work](../facades.md) |
| Facade | One of the crates `cratestack-pg`, `cratestack-api`, `cratestack-sqlite` and `cratestack-client`. Each exposes its library as `cratestack`, selected with Cargo's `package =` rename. | [How the facades work](../facades.md) |
| Vitrine crate | The crate named `cratestack`: documentation only, with no tests. `-p cratestack` gives a false green. | [Build and test the workspace](../build-and-test.md) |
| Model | A schema type stored in a table, with generated CRUD routes. | [What a schema generates](../generated-surface.md) |
| Procedure | A schema-declared operation with typed arguments and result, served as a route. | [What a schema generates](../generated-surface.md) |
| Policy | An `@@allow` or `@@deny` rule on a model, view or procedure. The server enforces it; the embedded store does not. | [What a schema generates](../generated-surface.md) |
| Transport | How a schema's operations reach the wire: REST routes (the default) or `transport rpc`. | [What a schema generates](../generated-surface.md) |
| Op ID | The dotted name of an RPC operation, such as `model.<Model>.<verb>` or `procedure.<name>`. | [What a schema generates](../generated-surface.md) |
| Codec | The wire encoding of a request or response: CBOR (the default) or JSON. | [What a schema generates](../generated-surface.md) |
| Envelope | The signed form of a request or response, opened and sealed by the envelope layer (COSE). | [Signed transport](../signed-transport.md) |
| `OpExecutor` | The transport-neutral execution layer (L3) in `cratestack-exec`; it admits idempotent and rate-limited operations. | [Building block view](05-building-block-view.md) |
| Contract digest | A SHA-256 over one operation's wire shape. A lock file of digests lets a server accept older clients. | [Contract lock](../contract-lock.md) |
| Studio | The admin and testing surface over a workspace's schemas, served by `cratestack studio run`. | [The CrateStack packages](../ecosystem.md) |
