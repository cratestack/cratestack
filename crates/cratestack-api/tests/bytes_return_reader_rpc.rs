//! cratestack#1427, reader stage: the generated Rust RPC client must read a
//! bare `Bytes` / `Bytes?` / `Bytes[]` / `@stream` of `Bytes` procedure
//! return both as the integer array every deployed server writes and as the
//! CBOR byte string a later server release will write. A stub server serves
//! literal CBOR for each shape, on the unary, batch and stream routes.

mod client {
    cratestack::include_client_schema!("tests/fixtures/bytes_return_reader_rpc.cstack");
}

use cratestack::axum::Router;
use cratestack::axum::body::Bytes;
use cratestack::axum::http::{HeaderValue, Uri, header};
use cratestack::axum::response::{IntoResponse, Response};
use cratestack_client_rust::{CborCodec, ClientConfig, CratestackClient};
use serde::Deserialize;

use client::cratestack_schema::procedures::{blob, blob_stream, blobs, maybe_blob};

/// `0x44 01020304` and `0x84 01020304`: a byte string and an integer array.
const BYTE_STRING: &[u8] = &[0x44, 1, 2, 3, 4];
const INT_ARRAY: &[u8] = &[0x84, 1, 2, 3, 4];

/// `[1,2]` and `[3]` as byte strings / integer arrays as byte strings or arrays.
const BS_ITEMS: [&[u8]; 2] = [&[0x42, 1, 2], &[0x41, 3]];
const ARR_ITEMS: [&[u8]; 2] = [&[0x82, 1, 2], &[0x81, 3]];

fn cbor(body: Vec<u8>, content_type: &'static str) -> Response {
    let mut response = body.into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    response
}

#[derive(Deserialize)]
struct ReqId {
    id: u64,
}

/// Stub `/rpc/*`: `byte_string` picks the encoding of every bytes value.
async fn stub(byte_string: bool, uri: Uri, body: Bytes) -> Response {
    let single = if byte_string { BYTE_STRING } else { INT_ARRAY };
    let items = if byte_string { BS_ITEMS } else { ARR_ITEMS };
    match uri.path() {
        "/rpc/procedure.blob" => cbor(single.to_vec(), "application/cbor"),
        "/rpc/procedure.maybeBlob" => cbor(single.to_vec(), "application/cbor"),
        "/rpc/procedure.blobs" | "/rpc/procedure.blobStream" => {
            cbor(items.concat(), "application/cbor-seq")
        }
        "/rpc/batch" => {
            let ids: Vec<ReqId> =
                cratestack::CratestackCodec::decode(&cratestack_codec_cbor::CborCodec, &body)
                    .expect("batch request");
            // `[{"id": <id>, "output": <value>}, ...]`, ops in request order:
            // blob, then maybeBlob.
            let mut out = vec![0x80 | ids.len() as u8];
            for (frame, value) in ids.iter().zip([single, single]) {
                out.extend([0xa2, 0x62, b'i', b'd', frame.id as u8]);
                out.extend([0x66, b'o', b'u', b't', b'p', b'u', b't']);
                out.extend(value);
            }
            cbor(out, "application/cbor")
        }
        other => panic!("unexpected stub route {other}"),
    }
}

async fn spawn(
    byte_string: bool,
) -> (
    client::cratestack_schema::client::Client<CborCodec>,
    tokio::task::JoinHandle<()>,
) {
    let router = Router::new().fallback(move |uri: Uri, body: Bytes| stub(byte_string, uri, body));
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

async fn drain<T>(
    mut rx: tokio::sync::mpsc::Receiver<Result<T, cratestack_client_rust::RpcClientError>>,
) -> Vec<T> {
    let mut items = Vec::new();
    while let Some(item) = rx.recv().await {
        items.push(item.expect("stream item"));
    }
    items
}

#[tokio::test]
async fn rpc_client_reads_both_encodings_of_every_bare_bytes_shape() {
    for byte_string in [false, true] {
        let (client, server) = spawn(byte_string).await;
        let procedures = client.procedures();

        let one = procedures.blob(&blob::Args { n: 1 }).await.expect("Bytes");
        assert_eq!(one, vec![1, 2, 3, 4], "byte_string={byte_string}");

        let some = procedures
            .maybe_blob(&maybe_blob::Args { n: 1 })
            .await
            .expect("Bytes?");
        assert_eq!(some, Some(vec![1, 2, 3, 4]), "byte_string={byte_string}");

        let many = procedures
            .blobs(&blobs::Args { n: 1 })
            .await
            .expect("Bytes[]");
        assert_eq!(
            drain(many).await,
            vec![vec![1, 2], vec![3]],
            "byte_string={byte_string}"
        );

        let stream = procedures
            .blob_stream(&blob_stream::Args { n: 1 })
            .await
            .expect("@stream");
        assert_eq!(
            drain(stream).await,
            vec![vec![1, 2], vec![3]],
            "byte_string={byte_string}"
        );

        let mut batch = client.batch();
        let first = procedures.blob(&blob::Args { n: 1 }).queue(&mut batch);
        let second = procedures
            .maybe_blob(&maybe_blob::Args { n: 1 })
            .queue(&mut batch);
        let mut results = batch.send().await.expect("batch");
        assert_eq!(results.take(first).expect("batch Bytes"), vec![1, 2, 3, 4]);
        assert_eq!(
            results.take(second).expect("batch Bytes?"),
            Some(vec![1, 2, 3, 4])
        );
        server.abort();
    }
}
