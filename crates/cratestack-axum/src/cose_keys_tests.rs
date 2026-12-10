use axum::body::Body;
use cratestack_cose::keyset::{PinnedVerifierResolver, decode_cose_keyset};
use cratestack_cose::{CoseAlg, Ed25519Signer, HmacSigner, P256Signer};
use http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use tower::ServiceExt;

use super::*;

const SEED: [u8; 32] = [0x11; 32];
const OTHER_SEED: [u8; 32] = [0x22; 32];
const SCALAR: [u8; 32] = [0x33; 32];

async fn get_keys(app: Router) -> (StatusCode, http::HeaderMap, Vec<u8>) {
    let response = app
        .oneshot(
            Request::get(COSE_KEYS_WELL_KNOWN_PATH)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, headers, body.to_vec())
}

#[tokio::test]
async fn serves_the_key_set_with_its_media_type_and_caching() {
    let old = Ed25519Signer::from_seed(&SEED).verify_key();
    let new = Ed25519Signer::from_seed(&OTHER_SEED).verify_key();
    let app = cose_keys_router(&[new.clone(), old.clone()]).expect("router");
    let (status, headers, body) = get_keys(app).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/cose-key-set");
    assert_eq!(headers[header::CACHE_CONTROL], COSE_KEYS_CACHE_CONTROL);
    let served = decode_cose_keyset(&body).expect("decodes");
    assert_eq!(served, vec![new.clone(), old.clone()]);
    // The client's pin turns the served set into a resolver.
    PinnedVerifierResolver::from_keyset(&body, &[old.thumbprint()]).expect("pins");
}

#[tokio::test]
async fn no_private_key_material_reaches_the_endpoint() {
    let p256 = P256Signer::from_scalar(&SCALAR).expect("scalar");
    let keys = [
        Ed25519Signer::from_seed(&SEED).verify_key(),
        p256.verify_key(),
    ];
    let (_, _, body) = get_keys(cose_keys_router(&keys).expect("router")).await;
    for secret in [&SEED, &SCALAR] {
        assert!(
            !body.windows(32).any(|window| window == secret),
            "secret in body"
        );
    }
    // An HMAC key is a signing secret: it cannot be mounted at all.
    let hmac = HmacSigner::new(CoseAlg::Hmac256_256, vec![0x44; 32]).expect("hmac");
    assert!(cose_keys_router(&[hmac.verify_key()]).is_err());
    assert!(cose_keys_router(&[]).is_err());
}
