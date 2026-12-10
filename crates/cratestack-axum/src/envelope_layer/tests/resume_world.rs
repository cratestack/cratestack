//! The world of the refusal tests: one verified whole stream and the
//! helpers that send a request and assert the sealed `400`.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use cratestack_core::{RequestDigest, ResponseBinding};
use http::StatusCode;

use super::chain_support::Surface;
use super::resume_support::*;
use super::support::*;

pub(super) const SURFACES: [Surface; 2] = [Surface::Rest, Surface::Rpc];
pub(super) const UNVERIFIED: &str = "not a resumable checkpoint";

pub(super) struct World {
    pub(super) surface: Surface,
    pub(super) hits: Arc<AtomicUsize>,
    pub(super) router: Router,
    pub(super) first: (Ask<'static>, RequestDigest),
    pub(super) whole: Verified,
}

pub(super) fn producer(hits: &Arc<AtomicUsize>) -> Producer {
    Producer {
        hits: hits.clone(),
        cursors: true,
    }
}

pub(super) async fn world(surface: Surface) -> World {
    let hits = Arc::new(AtomicUsize::new(0));
    let router = router(surface, RESUMABLE, producer(&hits));
    let who = ask(Who::Alice);
    let (request, digest) = who.request(surface).await;
    let answer = send(&router, request).await;
    let whole = verify(&answer.body, &who, surface, digest, None)
        .await
        .expect("verifies");
    hits.store(0, Ordering::SeqCst);
    World {
        surface,
        hits,
        router,
        first: (who, digest),
        whole,
    }
}

impl World {
    pub(super) fn checkpoint(&self, seq: u64) -> Cp {
        self.whole
            .checkpoints
            .iter()
            .find(|cp| cp.seq == seq && !cp.terminal)
            .expect("cp")
            .clone()
    }

    pub(super) fn terminal(&self) -> Cp {
        self.whole.checkpoints.last().expect("terminal").clone()
    }

    pub(super) fn resume(&self, who: Who, resume: Vec<String>) -> Ask<'static> {
        Ask { resume, ..ask(who) }
    }

    /// Send `ask` to `router`; the answer is a `400` and nothing ran.
    pub(super) async fn refused(&self, router: &Router, ask: Ask<'_>, what: &str) -> String {
        let (request, digest) = ask.request(self.surface).await;
        let answer = send(router, request).await;
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{what} ({:?})",
            self.surface
        );
        assert_eq!(
            self.hits.load(Ordering::SeqCst),
            0,
            "{what}: the handler ran"
        );
        let call = ask
            .call(self.surface)
            .types("application/cbor", "application/cbor");
        let bind = call.binding(Some(ResponseBinding {
            request: digest,
            status: 400,
        }));
        let opened = client(ask.who)
            .open_response(answer.body, &bind)
            .await
            .expect("the refusal is sealed");
        let body: serde_json::Value = minicbor_serde::from_slice(&opened.payload).expect("body");
        body["message"].as_str().unwrap_or_default().to_owned()
    }

    pub(super) async fn rejects(&self, ask: Ask<'_>, what: &str) {
        let message = self.refused(&self.router, ask, what).await;
        assert!(message.contains(UNVERIFIED), "{what}: {message}");
    }
}

pub(super) fn flip(bytes: &[u8], at: usize) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[at] ^= 0x01;
    out
}
