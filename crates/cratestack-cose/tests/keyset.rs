//! The published COSE_KeySet (ADR 0006 §8, cratestack#1012): the encoding,
//! rotation (old and new keys side by side), and pinning.

mod common;

use std::sync::Arc;

use bytes::Bytes;
use common::{ED25519_SEED, OTHER_ED25519_SEED, answering, hex, rpc_request};
use cratestack_core::{CratestackError, InMemoryNonceStore, RequestDigest, RequestKind};
use cratestack_cose::keyset::{
    MAX_KEYSET_KEYS, PinnedVerifierResolver, decode_cose_keyset, encode_cose_keyset,
};
use cratestack_cose::thumbprint::{ec2_p256_thumbprint, okp_ed25519_thumbprint};
use cratestack_cose::{CoseAlg, CoseEnvelope, CoseMode, CoseSigner, Ed25519Signer};

/// Kid computed by an independent implementation of RFC 9679 (Python
/// `hashlib` over hand-written deterministic CBOR) for the
/// published test keys: every language must reproduce these.
const ED25519_KID: &str = "be5de2f4bcdc383a";

/// The one-key set for the Ed25519 test key, byte for byte.
const ED25519_KEYSET: &str = "81a501010248be5de2f4bcdc383a0332200621582003a107bff3ce10be1d70dd18e74bc09967e4d6309ba50d5f1ddc8664125531b8";

#[test]
fn the_kid_is_the_first_eight_bytes_of_the_rfc9679_thumbprint() {
    let key = common::ed25519().verify_key();
    let x = key.ed25519_bytes().expect("ed25519");
    assert_eq!(key.thumbprint(), okp_ed25519_thumbprint(&x));
    assert_eq!(key.kid().as_slice(), &key.thumbprint()[..8]);
    let p256 = common::p256().verify_key();
    let point = p256.p256_sec1_uncompressed().expect("p256");
    let (x, y) = (
        point[1..33].try_into().unwrap(),
        point[33..].try_into().unwrap(),
    );
    assert_eq!(p256.thumbprint(), ec2_p256_thumbprint(&x, &y));
    assert_eq!(hex(&key.kid()), ED25519_KID);
    assert_eq!(hex(&encode_cose_keyset(&[key]).unwrap()), ED25519_KEYSET);
}

#[test]
fn a_keyset_round_trips_and_matches_coset() {
    let keys = vec![common::ed25519().verify_key(), common::p256().verify_key()];
    let bytes = encode_cose_keyset(&keys).expect("encode");
    assert_eq!(decode_cose_keyset(&bytes).expect("decode"), keys);

    // Independent reader: coset parses each COSE_Key and sees the same kid.
    use coset::{CborSerializable, CoseKey};
    let value: coset::cbor::Value = coset::cbor::de::from_reader(&bytes[..]).expect("cbor");
    let items = value.as_array().expect("array");
    assert_eq!(items.len(), 2);
    for (item, key) in items.iter().zip(&keys) {
        let mut one = Vec::new();
        coset::cbor::ser::into_writer(item, &mut one).expect("re-encode");
        let parsed = CoseKey::from_slice(&one).expect("coset parses it");
        assert_eq!(parsed.key_id, key.kid().to_vec());
    }
}

#[test]
fn private_and_secret_material_cannot_be_published() {
    let hmac = common::hmac(CoseAlg::Hmac256_256).verify_key();
    assert!(matches!(
        encode_cose_keyset(&[hmac]),
        Err(CratestackError::Validation(_))
    ));
    assert!(encode_cose_keyset(&[]).is_err());
    let many = vec![common::ed25519().verify_key(); MAX_KEYSET_KEYS + 1];
    assert!(encode_cose_keyset(&many).is_err());

    // The seed and scalar never appear in what a signer's key publishes.
    let bytes = encode_cose_keyset(&[common::ed25519().verify_key(), common::p256().verify_key()])
        .expect("encode");
    let contains = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(!contains(&ED25519_SEED));
    assert!(!contains(&common::unhex32(common::P256_SCALAR)));
}

#[test]
fn the_decoder_refuses_a_private_parameter_and_a_forged_kid() {
    let good = encode_cose_keyset(&[common::ed25519().verify_key()]).expect("encode");
    // Append `-4: d` (the private scalar) to the map.
    let mut with_d = good.clone();
    with_d[1] = 0xa6;
    with_d.push(0x23);
    with_d.push(0x58);
    with_d.push(32);
    with_d.extend_from_slice(&ED25519_SEED);
    assert!(decode_cose_keyset(&with_d).is_err());
    // A kid that is not the key's own prefix.
    let mut wrong_kid = good.clone();
    wrong_kid[6] ^= 1;
    assert!(decode_cose_keyset(&wrong_kid).is_err());
    // Trailing bytes, and a non-minimal head.
    let mut trailing = good.clone();
    trailing.push(0);
    assert!(decode_cose_keyset(&trailing).is_err());
    assert!(decode_cose_keyset(&[0x98, 0x01]).is_err());
    assert!(decode_cose_keyset(&[]).is_err());
}

fn server(seed: &[u8; 32]) -> CoseEnvelope {
    let signer: Arc<dyn CoseSigner> = Arc::new(Ed25519Signer::from_seed(seed));
    CoseEnvelope::server(
        CoseMode::Sign1,
        signer,
        common::resolver(),
        Arc::new(InMemoryNonceStore::new()),
    )
    .build()
    .expect("server")
}

fn client(resolver: PinnedVerifierResolver) -> CoseEnvelope {
    CoseEnvelope::client(
        CoseMode::Sign1,
        common::signer(CoseAlg::Ed25519),
        Arc::new(resolver),
    )
    .build()
    .expect("client")
}

async fn signed_by(seed: &[u8; 32]) -> (Bytes, cratestack_core::Binding<'static>) {
    let bind = answering(
        &rpc_request(),
        RequestDigest {
            kind: RequestKind::Unsigned,
            digest: [7; 32],
        },
        200,
    );
    let sealed = server(seed)
        .seal_response(b"\x01", &bind)
        .await
        .expect("seal");
    (sealed, bind)
}

/// Rotation: the set holds the old and the new key; each verifies its own
/// responses, and the `kid` selects the key.
#[tokio::test]
async fn old_and_new_keys_each_verify_their_own_messages() {
    let old = Ed25519Signer::from_seed(&ED25519_SEED).verify_key();
    let new = Ed25519Signer::from_seed(&OTHER_ED25519_SEED).verify_key();
    assert_ne!(old.kid(), new.kid());
    let published = decode_cose_keyset(&encode_cose_keyset(&[new.clone(), old.clone()]).unwrap())
        .expect("decode");
    let pinned = [old.thumbprint(), new.thumbprint()];
    let client = client(PinnedVerifierResolver::new(published, &pinned).expect("pin"));
    for seed in [&ED25519_SEED, &OTHER_ED25519_SEED] {
        let (sealed, bind) = signed_by(seed).await;
        let opened = client.open_response(sealed, &bind).await.expect("verifies");
        let expected = Ed25519Signer::from_seed(seed).verify_key().thumbprint();
        assert_eq!(opened.thumbprint, expected);
    }
}

/// Pinning: a key that the server publishes but the client did not pin at
/// enrolment is rejected, even though its signatures are valid.
#[tokio::test]
async fn a_response_signed_by_an_unpinned_key_is_rejected() {
    let old = Ed25519Signer::from_seed(&ED25519_SEED).verify_key();
    let new = Ed25519Signer::from_seed(&OTHER_ED25519_SEED).verify_key();
    let published = vec![old.clone(), new];
    let client = client(PinnedVerifierResolver::new(published, &[old.thumbprint()]).expect("pin"));
    let (pinned_msg, bind) = signed_by(&ED25519_SEED).await;
    client
        .open_response(pinned_msg, &bind)
        .await
        .expect("pinned key verifies");
    let (unpinned_msg, bind) = signed_by(&OTHER_ED25519_SEED).await;
    let rejected = client.open_response(unpinned_msg, &bind).await;
    assert!(
        matches!(rejected, Err(CratestackError::Unauthorized(_))),
        "{rejected:?}"
    );
}

#[test]
fn pinning_a_set_with_none_of_the_pinned_keys_fails() {
    let other = Ed25519Signer::from_seed(&OTHER_ED25519_SEED).verify_key();
    assert!(PinnedVerifierResolver::new(vec![other], &[[0; 32]]).is_err());
}
