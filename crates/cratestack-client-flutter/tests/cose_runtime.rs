//! `FlutterRuntime::with_envelope` (cratestack#1011): the Flutter runtime
//! seals and opens through the Rust client's real envelope, and the refusals
//! that keep a config and its envelope from disagreeing.
//!
//! The refusals need no server. The signed round trip runs against the
//! example server of `crates/cratestack-api` (`cose_roundtrip_server`), the
//! one `package:cratestack_cbor`'s live test uses: set CRATESTACK_COSE_SERVER
//! to the built example (`cargo build -p cratestack-api --features cose
//! --example cose_roundtrip_server`). Without it that test skips, unless
//! CRATESTACK_COSE_REQUIRE_LIVE=1, which fails it.

#![cfg(feature = "cose")]

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};

use cratestack_client_flutter::cose::{FlutterClientEnvelope, FlutterCoseAlg, FlutterServerKey};
use cratestack_client_flutter::{
    FlutterChunkWire, FlutterHeader, FlutterRequest, FlutterRuntime, FlutterRuntimeCodec,
    FlutterRuntimeConfig, FlutterRuntimeEnvelope, FlutterRuntimeError,
    FlutterRuntimeTransportConfig, FlutterStateStoreConfig,
};
use cratestack_client_rust::RuntimeErrorCode;
use cratestack_core::OpContracts;

const AUDIENCE: &str = "roundtrip";
const BAD_INPUT: u32 = RuntimeErrorCode::BadInput as u32;

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
        .collect()
}

fn seed(start: u8) -> Vec<u8> {
    (0..32).map(|index| start + index).collect()
}

/// `ed25519_other` of `keys.json`: the public half of the server's seed.
fn server_public() -> Vec<u8> {
    unhex("cd14b37f956e953194ff7fb73b3d81dcc561d61a7538094b7c3e1a643ee5f3aa")
}

fn sign1() -> FlutterClientEnvelope {
    let keys = vec![FlutterServerKey {
        alg: FlutterCoseAlg::Ed25519,
        bytes: server_public(),
    }];
    FlutterClientEnvelope::ed25519_seed(seed(0), keys, AUDIENCE.to_owned(), None).expect("sign1")
}

fn mac0() -> FlutterClientEnvelope {
    let keys = vec![FlutterServerKey {
        alg: FlutterCoseAlg::Hmac256_64,
        bytes: seed(0x40),
    }];
    FlutterClientEnvelope::hmac(
        FlutterCoseAlg::Hmac256_64,
        seed(0x40),
        keys,
        AUDIENCE.to_owned(),
        None,
    )
    .expect("mac0")
}

fn config(base_url: &str, envelope: FlutterRuntimeEnvelope) -> FlutterRuntimeConfig {
    FlutterRuntimeConfig {
        base_url: base_url.to_owned(),
        state_store: FlutterStateStoreConfig::InMemory,
        transport: FlutterRuntimeTransportConfig {
            codec: FlutterRuntimeCodec::Cbor,
            envelope,
        },
    }
}

fn echo(path: &str) -> FlutterRequest {
    FlutterRequest {
        method: "POST".to_owned(),
        path: path.to_owned(),
        canonical_query: None,
        headers: Vec::<FlutterHeader>::new(),
        body: br#"{"args":{"message":"hi"}}"#.to_vec(),
    }
}

fn refused<T>(result: Result<T, FlutterRuntimeError>) -> FlutterRuntimeError {
    match result {
        Ok(_) => panic!("expected a refusal"),
        Err(error) => error,
    }
}

fn bad_input(error: &FlutterRuntimeError) -> &str {
    assert_eq!(error.code, BAD_INPUT, "{error:?}");
    &error.message
}

/// The digests of nothing: these tests never reach the network, so the
/// table only has to exist.
const NO_CONTRACTS: OpContracts = &[("procedure.echo", [7; 32])];

#[test]
fn a_config_that_names_an_envelope_without_one_says_what_to_do() {
    for named in [
        FlutterRuntimeEnvelope::CoseSign1,
        FlutterRuntimeEnvelope::CoseMac0,
    ] {
        let error = refused(FlutterRuntime::new(config("http://127.0.0.1:1", named)));
        assert!(bad_input(&error).contains("with_envelope"), "{error:?}");
    }
}

#[test]
fn an_envelope_the_config_does_not_name_is_refused() {
    let refused_by = |named, envelope: &FlutterClientEnvelope| {
        refused(FlutterRuntime::with_envelope(
            config("http://127.0.0.1:1", named),
            envelope,
            NO_CONTRACTS,
        ))
    };
    let none = refused_by(FlutterRuntimeEnvelope::None, &sign1());
    assert!(bad_input(&none).contains("names None"), "{none:?}");
    let mode = refused_by(FlutterRuntimeEnvelope::CoseMac0, &sign1());
    assert!(bad_input(&mode).contains("CoseSign1"), "{mode:?}");
    let mode = refused_by(FlutterRuntimeEnvelope::CoseSign1, &mac0());
    assert!(bad_input(&mode).contains("CoseMac0"), "{mode:?}");
}

#[test]
fn a_raw_rest_path_has_no_route_to_bind_and_a_stream_is_refused() {
    let runtime = FlutterRuntime::with_envelope(
        config("http://127.0.0.1:1", FlutterRuntimeEnvelope::CoseSign1),
        &sign1(),
        NO_CONTRACTS,
    )
    .expect("runtime");
    let rest = refused(runtime.execute(echo("/$procs/echo")));
    assert!(bad_input(&rest).contains("RPC"), "{rest:?}");
    let mut chunks = Vec::new();
    let stream = refused(
        runtime.execute_streamed(echo("/rpc/procedure.echo"), |chunk| {
            chunks.push(chunk);
            true
        }),
    );
    assert_eq!(
        stream.remote_code.as_deref(),
        Some("envelope_streams_unsupported"),
        "{stream:?}"
    );
    assert!(
        !chunks
            .iter()
            .any(|c| matches!(c, FlutterChunkWire::Item(_))),
        "a refused stream delivers no item"
    );
}

/// One running example server, killed on drop.
struct Server {
    child: Child,
    port: u16,
    contracts: OpContracts,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(executable: &str, mode: &str) -> Server {
    let mut child = Command::new(executable)
        .args(["--mode", mode])
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn the example server");
    let stdout = child.stdout.take().expect("stdout");
    let mut contracts = Vec::new();
    for line in BufReader::new(stdout).lines() {
        let line = line.expect("line");
        let parts: Vec<&str> = line.split(' ').collect();
        match parts.as_slice() {
            ["contract", _, route, hex] => {
                let digest: [u8; 32] = unhex(hex).try_into().expect("32 bytes");
                let route: &'static str = Box::leak((*route).to_owned().into_boxed_str());
                contracts.push((route, digest));
            }
            ["listening", port] => {
                return Server {
                    child,
                    port: port.parse().expect("port"),
                    contracts: Box::leak(contracts.into_boxed_slice()),
                };
            }
            _ => {}
        }
    }
    panic!("the example server exited before it listened");
}

#[test]
fn a_signed_unary_call_round_trips_through_the_flutter_runtime() {
    let require = std::env::var("CRATESTACK_COSE_REQUIRE_LIVE").is_ok_and(|v| v == "1");
    let Some(executable) = std::env::var("CRATESTACK_COSE_SERVER")
        .ok()
        .filter(|path| !path.is_empty())
    else {
        assert!(
            !require,
            "CRATESTACK_COSE_SERVER is not set, and live tests are required"
        );
        eprintln!("skipped: CRATESTACK_COSE_SERVER is not set");
        return;
    };
    for (mode, named, envelope, alg) in [
        ("sign1", FlutterRuntimeEnvelope::CoseSign1, sign1(), "-19"),
        ("mac0", FlutterRuntimeEnvelope::CoseMac0, mac0(), "4"),
    ] {
        let server = start(&executable, mode);
        let base = format!("http://127.0.0.1:{}", server.port);
        let runtime =
            FlutterRuntime::with_envelope(config(&base, named), &envelope, server.contracts)
                .expect("runtime");
        let response = runtime
            .execute(echo("/rpc/procedure.echo"))
            .unwrap_or_else(|error| panic!("{mode}: {error:?}"));
        assert_eq!(response.status_code, 200, "{mode}");
        let body: serde_json::Value = serde_json::from_slice(&response.body).expect("JSON");
        assert_eq!(body["message"], "hi", "{mode}");
        assert!(
            body["signer"].as_str().is_some_and(|s| s.contains(alg)),
            "{mode}: the server saw a signature by alg {alg}: {body}"
        );
    }
}
