//! cratestack#1427, reader stage: the generated Rust REST client must read a
//! bare `Bytes` / `Bytes?` / `Bytes[]` / `@stream` of `Bytes` procedure
//! return both as the integer array every deployed server writes and as the
//! CBOR byte string a later server release will write. A stub server serves
//! literal CBOR for each shape, on the unary and list routes.

mod client {
    cratestack::include_client_schema!("tests/fixtures/bytes_return_reader_rest.cstack");
}

use cratestack::axum::Router;
use cratestack::axum::http::{HeaderValue, Uri, header};
use cratestack::axum::response::{IntoResponse, Response};
use cratestack_client_rust::{CborCodec, ClientConfig, CratestackClient};

use client::cratestack_schema::procedures::{blob, blob_stream, blobs, maybe_blob};

/// `0x44 01020304` and `0x84 01020304`: a byte string and an integer array.
const BYTE_STRING: &[u8] = &[0x44, 1, 2, 3, 4];
const INT_ARRAY: &[u8] = &[0x84, 1, 2, 3, 4];

/// `[1,2]` and `[3]` as byte strings / integer arrays.
const BS_ITEMS: [&[u8]; 2] = [&[0x42, 1, 2], &[0x41, 3]];
const ARR_ITEMS: [&[u8]; 2] = [&[0x82, 1, 2], &[0x81, 3]];

fn cbor(body: Vec<u8>, content_type: &'static str) -> Response {
    let mut response = body.into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    response
}

/// Stub `/$procs/*`: `byte_string` picks the encoding of every bytes value.
async fn stub(byte_string: bool, uri: Uri) -> Response {
    let single = if byte_string { BYTE_STRING } else { INT_ARRAY };
    let items = if byte_string { BS_ITEMS } else { ARR_ITEMS };
    match uri.path() {
        "/$procs/blob" => cbor(single.to_vec(), "application/cbor"),
        "/$procs/maybeBlob" => cbor(single.to_vec(), "application/cbor"),
        "/$procs/blobs" | "/$procs/blobStream" => cbor(items.concat(), "application/cbor-seq"),
        other => panic!("unexpected stub route {other}"),
    }
}

async fn spawn(
    byte_string: bool,
) -> (
    client::cratestack_schema::client::Client<CborCodec>,
    tokio::task::JoinHandle<()>,
) {
    let router = Router::new().fallback(move |uri: Uri| stub(byte_string, uri));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        cratestack::axum::serve(listener, router).await.unwrap();
    });
    // ring is chosen here on purpose (cratestack#440): aws-lc-rs is cratestack#334.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let base_url = reqwest::Url::parse(&format!("http://{addr}")).unwrap();
    let runtime = CratestackClient::new(ClientConfig::new(base_url), CborCodec);
    (
        client::cratestack_schema::client::Client::new(runtime),
        server,
    )
}

#[tokio::test]
async fn rest_client_reads_both_encodings_of_every_bare_bytes_shape() {
    for byte_string in [false, true] {
        let (client, server) = spawn(byte_string).await;
        let procedures = client.procedures();

        let one = procedures
            .blob(&blob::Args { n: 1 }, &[])
            .await
            .expect("Bytes");
        assert_eq!(one, vec![1, 2, 3, 4], "byte_string={byte_string}");

        let some = procedures
            .maybe_blob(&maybe_blob::Args { n: 1 }, &[])
            .await
            .expect("Bytes?");
        assert_eq!(some, Some(vec![1, 2, 3, 4]), "byte_string={byte_string}");

        let many = procedures
            .blobs(&blobs::Args { n: 1 }, &[])
            .await
            .expect("Bytes[]");
        assert_eq!(many, vec![vec![1, 2], vec![3]], "byte_string={byte_string}");

        let stream = procedures
            .blob_stream(&blob_stream::Args { n: 1 }, &[])
            .await
            .expect("@stream");
        assert_eq!(
            stream,
            vec![vec![1, 2], vec![3]],
            "byte_string={byte_string}"
        );

        server.abort();
    }
}
