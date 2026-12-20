//! ADR 0019 D5 (PR A): a validator on a `type` field runs on a procedure
//! argument over REST, JSON and CBOR. In-process against `db = None`, so no
//! Postgres: `authorize_with_db`, where the check lives, is the same
//! generated code under `db = Postgres`. The RPC half is
//! `type_validators_rpc.rs`; both read the one table in
//! `type_validators_support`.

mod type_validators_support;

use cratestack::axum::body::{Body, to_bytes};
use cratestack::axum::http::{Request, StatusCode};
use cratestack::{CratestackCodec, CratestackContext, CratestackError, include_server_schema};
use cratestack_codec_cbor::CborCodec;
use cratestack_codec_json::JsonCodec;
use tower::ServiceExt;
use type_validators_support::cases;

include_server_schema!("tests/fixtures/type_validators_rest.cstack", db = None);

use cratestack_schema::procedures as p;

#[derive(Clone, Default)]
struct Procedures;

macro_rules! reply {
    ($name:ident) => {
        fn $name(
            &self,
            _db: &cratestack_schema::Cratestack,
            _ctx: &CratestackContext,
            _args: p::$name::Args,
            _authorized: p::$name::Authorized,
        ) -> impl core::future::Future<Output = Result<p::$name::Output, CratestackError>> + Send {
            async { Ok(cratestack_schema::Reply { ok: true }) }
        }
    };
}

impl p::ProcedureRegistry for Procedures {
    reply!(greet);
    reply!(open_account);
    reply!(relabel);
    reply!(plain);
    reply!(walk);
    reply!(meet);
    reply!(deep);
    reply!(fill);
}

#[derive(Clone)]
struct Authenticated;

impl cratestack::AuthProvider for Authenticated {
    type Error = CratestackError;

    fn authenticate(
        &self,
        _request: &cratestack::RequestContext<'_>,
    ) -> impl core::future::Future<Output = Result<CratestackContext, Self::Error>> + Send {
        core::future::ready(Ok(CratestackContext::authenticated([(
            "id".to_owned(),
            cratestack::Value::Int(1),
        )])))
    }
}

fn router<C: cratestack::HttpTransport>(codec: C) -> cratestack::axum::Router {
    let db = cratestack_schema::Cratestack::builder().build();
    cratestack_schema::axum::router(
        db,
        Procedures,
        (),
        codec,
        Authenticated,
        cratestack::DEFAULT_BODY_LIMIT_BYTES,
    )
}

async fn post(
    router: cratestack::axum::Router,
    content_type: &'static str,
    procedure: &str,
    body: Vec<u8>,
) -> (StatusCode, Vec<u8>) {
    let response = router
        .oneshot(
            Request::post(format!("/$procs/{procedure}"))
                .header("content-type", content_type)
                .header("accept", content_type)
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, bytes.to_vec())
}

/// Every case of the shared table, against the codec `encode`/`decode`
/// speak: accepted ones answer 200, rejected ones the 422 envelope a model
/// input's failed validator also answers, with the path in the message.
macro_rules! run_table {
    ($router:expr, $codec:expr, $content_type:expr) => {
        for case in cases() {
            let body = $codec.encode(&case.body).expect("body encodes");
            let (status, bytes) = post($router, $content_type, case.procedure, body).await;
            match case.rejected {
                None => assert_eq!(status, StatusCode::OK, "{}", case.label),
                Some(message) => {
                    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{}", case.label);
                    let error: cratestack::CratestackErrorResponse =
                        $codec.decode(&bytes).expect("error envelope decodes");
                    assert_eq!(error.code, "VALIDATION_ERROR", "{}", case.label);
                    assert_eq!(error.message, message, "{}", case.label);
                }
            }
        }
    };
}

#[tokio::test]
async fn json_arguments_are_validated() {
    run_table!(router(JsonCodec), JsonCodec, JsonCodec::CONTENT_TYPE);
}

#[tokio::test]
async fn cbor_arguments_are_validated() {
    run_table!(router(CborCodec), CborCodec, CborCodec::CONTENT_TYPE);
}

/// The check is in `authorize_with_db`, which every caller of
/// `invoke_with_db` passes through, not in a transport handler: a cron job
/// or worker is validated by the same call. It precedes `@allow`, as a model
/// input's `validate` precedes its create policy, so an anonymous caller
/// learns the argument is invalid before it learns it is not allowed.
async fn call(
    db: &cratestack_schema::Cratestack,
    message: &str,
    ctx: &CratestackContext,
) -> Result<(), CratestackError> {
    let args = p::greet::Args {
        args: cratestack_schema::Greeting {
            message: message.to_owned(),
        },
    };
    p::greet::invoke_with_db(db, &args, ctx, |_authorized| async { Ok(()) }).await
}

#[tokio::test]
async fn a_non_http_caller_is_validated_before_policy() {
    let db = cratestack_schema::Cratestack::builder().build();
    let signed_in = CratestackContext::authenticated([("id".into(), cratestack::Value::Int(1))]);
    let anonymous = CratestackContext::anonymous();

    let invalid = call(&db, "hi", &signed_in).await.unwrap_err();
    assert!(
        matches!(&invalid, CratestackError::Validation(m)
            if m == "field 'args.message' length 2 is below minimum 3"),
        "{invalid:?}"
    );
    call(&db, "hello", &signed_in)
        .await
        .expect("valid arguments pass");

    assert!(matches!(
        call(&db, "hi", &anonymous).await.unwrap_err(),
        CratestackError::Validation(_)
    ));
    assert!(matches!(
        call(&db, "hello", &anonymous).await.unwrap_err(),
        CratestackError::Forbidden(_)
    ));
}

/// The check is the first statement of all four lifecycle helpers, not only of
/// the two that take a `db`: the repository's own tests call `authorize` and
/// `invoke` (`cratestack-pg/tests/include_schema.rs`), and a helper that skips
/// validation hands the registry an argument the schema says is invalid. For
/// each helper an invalid argument is refused before `@allow` is evaluated
/// (an anonymous caller still learns it is invalid, not that it is
/// forbidden) and before the body runs.
#[tokio::test]
async fn every_lifecycle_helper_validates_not_only_the_ones_that_take_a_db() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let db = cratestack_schema::Cratestack::builder().build();
    let signed_in = CratestackContext::authenticated([("id".into(), cratestack::Value::Int(1))]);
    let anonymous = CratestackContext::anonymous();
    let args = |message: &str| p::greet::Args {
        args: cratestack_schema::Greeting {
            message: message.to_owned(),
        },
    };
    let (invalid, valid) = (args("hi"), args("hello"));
    let is_invalid = |error: CratestackError| {
        matches!(&error, CratestackError::Validation(m)
            if m == "field 'args.message' length 2 is below minimum 3")
    };

    for ctx in [&signed_in, &anonymous] {
        let ran = AtomicBool::new(false);
        assert!(is_invalid(p::greet::authorize(&invalid, ctx).unwrap_err()));
        assert!(is_invalid(
            p::greet::invoke(&invalid, ctx, || async {
                ran.store(true, Ordering::SeqCst);
                Ok(())
            })
            .await
            .unwrap_err()
        ));
        assert!(
            !ran.load(Ordering::SeqCst),
            "the body ran for an invalid argument"
        );
        assert!(is_invalid(
            p::greet::authorize_with_db(&db, &invalid, ctx)
                .await
                .unwrap_err()
        ));
        assert!(is_invalid(
            p::greet::invoke_with_db(&db, &invalid, ctx, |_| async { Ok(()) })
                .await
                .unwrap_err()
        ));
    }

    // Valid arguments pass all four for a caller `@allow` admits.
    p::greet::authorize(&valid, &signed_in).expect("authorize");
    p::greet::invoke(&valid, &signed_in, || async { Ok(()) })
        .await
        .expect("invoke");
    p::greet::authorize_with_db(&db, &valid, &signed_in)
        .await
        .expect("authorize_with_db");
    p::greet::invoke_with_db(&db, &valid, &signed_in, |_| async { Ok(()) })
        .await
        .expect("invoke_with_db");
    // ...and `@allow` still decides after validation.
    assert!(matches!(
        p::greet::authorize(&valid, &anonymous).unwrap_err(),
        CratestackError::Forbidden(_)
    ));
}

/// `Plain` has no validator, so its `Args` needs no impl and gets none; a `type`
/// that holds a validated one does. Compiling these calls is the assertion.
#[test]
fn a_validated_type_and_the_arguments_that_hold_one_implement_the_trait() {
    use cratestack::ValidateFields;
    fn implements<T: ValidateFields>() {}
    implements::<cratestack_schema::Greeting>();
    implements::<cratestack_schema::Owner>();
    implements::<p::greet::Args>();
    implements::<p::relabel::Args>();
    let tag = cratestack_schema::Tag { label: "x".into() };
    assert!(tag.validate().is_err());
}

/// `@items` runs where the other validators do, so it precedes `@allow`: an
/// anonymous caller with a list one over its limit learns the list is too
/// long, and one at the limit learns it is not allowed. Exactly the limit
/// passes, one above does not.
#[tokio::test]
async fn a_list_over_its_limit_is_refused_before_allow_and_the_body() {
    let db = cratestack_schema::Cratestack::builder().build();
    let signed_in = CratestackContext::authenticated([("id".into(), cratestack::Value::Int(1))]);
    let anonymous = CratestackContext::anonymous();
    let args = |names: usize| p::fill::Args {
        args: cratestack_schema::Basket {
            names: vec!["n".to_owned(); names],
            lines: Vec::new(),
        },
    };
    let too_long = "field 'args.names' item count 4 exceeds maximum 3";

    for ctx in [&signed_in, &anonymous] {
        let error = p::fill::authorize_with_db(&db, &args(4), ctx)
            .await
            .unwrap_err();
        assert!(
            matches!(&error, CratestackError::Validation(m) if m == too_long),
            "{error:?}"
        );
        assert!(matches!(
            p::fill::invoke_with_db(&db, &args(4), ctx, |_| async { Ok(()) })
                .await
                .unwrap_err(),
            CratestackError::Validation(_)
        ));
    }
    p::fill::authorize_with_db(&db, &args(3), &signed_in)
        .await
        .expect("exactly the limit passes");
    assert!(matches!(
        p::fill::authorize_with_db(&db, &args(3), &anonymous)
            .await
            .unwrap_err(),
        CratestackError::Forbidden(_)
    ));
}

/// What a list far over its limit costs today, pinned so a change is seen:
/// the body (at the default limit, 2 MiB) is decoded in full, a `Vec` of every
/// item is built, and only then is the count read. The message carries the
/// whole list's size, which is the witness: counting did not stop at the limit
/// plus one. The body-size limit is what bounds the work, not `@items`.
#[tokio::test]
async fn a_body_of_small_items_is_decoded_in_full_before_the_count_is_read() {
    let items = (cratestack::DEFAULT_BODY_LIMIT_BYTES - 64) / 4; // `"a",` is 4 bytes
    let mut body = String::from(r#"{"args":{"lines":[],"names":["#);
    body.push_str(&vec!["\"a\""; items].join(","));
    body.push_str("]}}");
    assert!(
        body.len() <= cratestack::DEFAULT_BODY_LIMIT_BYTES,
        "within the body limit"
    );
    let (status, bytes) = post(
        router(JsonCodec),
        JsonCodec::CONTENT_TYPE,
        "fill",
        body.into_bytes(),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let error: cratestack::CratestackErrorResponse = JsonCodec.decode(&bytes).expect("envelope");
    assert_eq!(
        error.message,
        format!("field 'args.names' item count {items} exceeds maximum 3")
    );
}
