//! The generated `client::Procedures` trait and `FakeProcedures` on unary
//! RPC procedures: the fake answers through `&dyn Procedures`, a procedure
//! without a handler is unimplemented, and the real client implements the
//! trait, checked against the real server.

use std::sync::Arc;

use cratestack_client_rust::{ClientConfig, CratestackClient, RpcClientError};
use cratestack_codec_cbor::CborCodec;
use rpc_client_example::{
    StaticAuthId,
    cratestack_schema::{
        self, CounterDelta, CounterValue, GreetArgs, GreetReply,
        client::{FakeProcedures, Procedures},
        procedures,
    },
};
use url::Url;

fn greet_args(name: &str) -> procedures::greet::Args {
    procedures::greet::Args {
        args: GreetArgs {
            name: name.to_owned(),
        },
    }
}

#[test]
fn the_trait_is_dyn_compatible() {
    let _: Arc<dyn Procedures> = Arc::new(FakeProcedures::new());
}

#[tokio::test]
async fn the_fake_answers_through_the_trait_object() {
    let fake = FakeProcedures::new().on_greet(|args| {
        Ok(GreetReply {
            message: format!("fake, {}", args.args.name),
        })
    });
    let procedures: Arc<dyn Procedures> = Arc::new(fake);

    let reply = procedures.greet(&greet_args("ada")).await.expect("handled");
    assert_eq!(reply.message, "fake, ada");
}

#[tokio::test]
async fn a_procedure_without_a_handler_is_unimplemented() {
    let fake = FakeProcedures::new().on_greet(|_| {
        Ok(GreetReply {
            message: String::new(),
        })
    });
    let args = procedures::increment::Args {
        args: CounterDelta { by: 1 },
    };
    let error = Procedures::increment(&fake, &args)
        .await
        .expect_err("no handler");
    match error {
        RpcClientError::Remote(remote) => assert_eq!(remote.body.code, "unimplemented"),
        other => panic!("expected the unimplemented error, got {other:?}"),
    }
}

#[tokio::test]
async fn a_handler_error_is_returned_as_is() {
    let fake = FakeProcedures::new()
        .on_increment(|_| Err(RpcClientError::BadInput("negative".to_owned())));
    let args = procedures::increment::Args {
        args: CounterDelta { by: -1 },
    };
    let result: Result<CounterValue, _> = Procedures::increment(&fake, &args).await;
    assert!(matches!(result, Err(RpcClientError::BadInput(_))));
}

#[tokio::test]
async fn the_real_client_implements_the_trait() {
    let app = rpc_procedures_example::build_router();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener should bind");
    let address = listener.local_addr().expect("listener address");
    let _server = tokio::spawn(async move {
        axum::serve(listener, app).await.expect("server should run");
    });
    let base_url = Url::parse(&format!("http://{address}/")).expect("base URL parses");
    let runtime = CratestackClient::new(ClientConfig::new(base_url), CborCodec)
        .with_request_authorizer(Arc::new(StaticAuthId(1)));
    let client = cratestack_schema::client::Client::new(runtime);
    let procedures = client.procedures();
    let procedures: &dyn Procedures = &procedures;

    let reply = procedures
        .greet(&greet_args("world"))
        .await
        .expect("served");
    assert_eq!(reply.message, "hello, world!");
}
