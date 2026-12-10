//! `(kid, cti)`-derived idempotency keys (cratestack#1017): the header
//! wins, a resend replays inside the TTL, and the store sees one key per
//! distinct `(kid, cti)`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use cratestack_core::idempotency_record::{IdempotencyRecord, ReservationOutcome};
use cratestack_core::{CratestackError, IdempotencyStore};

use super::tests_admission::{input, participating};
use crate::{Admission, OpExecutor, SignedIdentity};

/// A store that honours expiry and records every key it was asked about.
#[derive(Default)]
struct MemoryStore {
    rows: Mutex<HashMap<String, (SystemTime, Option<IdempotencyRecord>)>>,
    keys_seen: Mutex<Vec<String>>,
}

#[async_trait]
impl IdempotencyStore for MemoryStore {
    async fn reserve_or_fetch(
        &self,
        principal: &str,
        key: &str,
        hash: [u8; 32],
        expires_at: SystemTime,
    ) -> Result<ReservationOutcome, CratestackError> {
        self.keys_seen.lock().unwrap().push(key.to_owned());
        let mut rows = self.rows.lock().unwrap();
        if let Some((exp, rec)) = rows.get(key)
            && *exp > SystemTime::now()
        {
            return Ok(match rec {
                Some(r) => ReservationOutcome::Replay(r.clone()),
                None => ReservationOutcome::InFlight,
            });
        }
        rows.insert(key.to_owned(), (expires_at, None));
        let _ = (principal, hash);
        Ok(ReservationOutcome::Reserved {
            token: uuid::Uuid::nil(),
        })
    }

    async fn complete(
        &self,
        principal: &str,
        key: &str,
        _token: uuid::Uuid,
        status: u16,
        _headers: &[u8],
        body: &[u8],
    ) -> Result<(), CratestackError> {
        let mut rows = self.rows.lock().unwrap();
        let row = rows.get_mut(key).expect("completed a key never reserved");
        row.1 = Some(IdempotencyRecord {
            key: key.to_owned(),
            principal_fingerprint: principal.to_owned(),
            request_hash: [7u8; 32],
            response_status: status,
            response_headers: Vec::new(),
            response_body: body.to_vec(),
            created_at: SystemTime::UNIX_EPOCH,
            expires_at: row.0,
        });
        Ok(())
    }

    async fn release(&self, _: &str, _: &str, _: uuid::Uuid) -> Result<(), CratestackError> {
        Ok(())
    }
}

const ID: SignedIdentity<'static> = SignedIdentity {
    kid: "dev-1",
    cti: &[0xab, 0x01],
};

/// Run one call the way a transport does; returns whether the handler ran.
async fn call(executor: &OpExecutor, input: &crate::OpInput<'_>) -> bool {
    match executor.admit(input).await.unwrap() {
        Admission::Reserved { token } => {
            let key = input.effective_idempotency_key().unwrap();
            executor
                .complete(input.principal, &key, token, 200, &[], b"ok")
                .await;
            true
        }
        Admission::Replay(_) => false,
        other => panic!("unexpected admission {:?}", std::mem::discriminant(&other)),
    }
}

#[tokio::test]
async fn resend_within_the_ttl_replays_and_the_handler_runs_once() {
    let store = Arc::new(MemoryStore::default());
    let executor = OpExecutor::new(Some(store.clone()), Duration::from_secs(60));
    let req = || input(participating(), None).with_signed_identity(ID);

    let runs = [call(&executor, &req()).await, call(&executor, &req()).await];

    assert_eq!(runs, [true, false], "handler must run exactly once");
}

#[tokio::test]
async fn an_explicit_header_key_wins_over_the_derived_key() {
    let store = Arc::new(MemoryStore::default());
    let executor = OpExecutor::new(Some(store.clone()), Duration::from_secs(60));

    call(
        &executor,
        &input(participating(), Some("hdr")).with_signed_identity(ID),
    )
    .await;

    assert_eq!(*store.keys_seen.lock().unwrap(), ["hdr"]);
}

#[tokio::test]
async fn distinct_identities_get_distinct_keys_even_with_colons_in_the_kid() {
    let a = SignedIdentity {
        kid: "a:1",
        cti: &[2],
    };
    let b = SignedIdentity {
        kid: "a",
        cti: &[0x31, 0x3a, 2],
    };
    let c = SignedIdentity {
        kid: "a:1",
        cti: &[3],
    };
    assert_ne!(a.idempotency_key(), b.idempotency_key());
    assert_ne!(a.idempotency_key(), c.idempotency_key());
    assert_eq!(a.idempotency_key(), a.idempotency_key());
}

#[tokio::test]
async fn no_header_and_no_identity_still_bypasses() {
    let store = Arc::new(MemoryStore::default());
    let executor = OpExecutor::new(Some(store.clone()), Duration::from_secs(60));
    let admission = executor.admit(&input(participating(), None)).await.unwrap();
    assert!(matches!(admission, Admission::Bypass));
    assert!(store.keys_seen.lock().unwrap().is_empty());
}
