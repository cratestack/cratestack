# Build and test the workspace

This page lists the commands to build, test and check the CrateStack workspace, and the traps that make a run look green when it is not. The contribution workflow is in [CONTRIBUTING.md](../CONTRIBUTING.md).

Building from source:

```bash
# --exclude embedded_flutter_native: that crate needs flutter_rust_bridge-generated
# glue that isn't checked in, so a bare --workspace build fails on a fresh checkout.
cargo build --workspace --exclude embedded_flutter_native
cargo test  --workspace --exclude embedded_flutter_native
just all-checks     # the canonical pre-PR gate: fmt, clippy, check, cargo-deny
```

Never pass `--all-features`: it does not compile. It turns on
`cratestack-client-flutter`'s `frb-glue` feature, which needs the same
uncommitted `flutter_rust_bridge` glue (E0583), and `cratestack-pg`'s
`crypto-aws-lc-rs`, an empty feature that exists only to fail loudly rather
than let `install_fips_crypto_provider` report success without installing a
FIPS provider ([#334](https://github.com/cratestack/cratestack/issues/334)).
