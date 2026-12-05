//! The generated `client::Procedures` trait and `FakeProcedures` on the REST
//! binding. REST procedure methods take per-call headers; the trait passes
//! none. The fake answers through `&dyn Procedures`, a procedure without a
//! handler is unimplemented, and the real client implements the trait,
//! checked against the real server.

mod support;

use std::sync::Arc;

use cratestack_client_rust::ClientError;
use step_up_procedures_example::clients::rest::cratestack_schema::{
    Balance, BalanceArgs, PayInvoiceArgs,
    client::{FakeProcedures, Procedures},
    procedures,
};
use step_up_procedures_example::clients::rest_client;
use step_up_procedures_example::issuer::Authentication;
use support::service;

fn balance_args() -> procedures::balance::Args {
    procedures::balance::Args {
        args: BalanceArgs {
            account: "main".to_owned(),
        },
    }
}

#[test]
fn the_trait_is_dyn_compatible() {
    let _: Arc<dyn Procedures> = Arc::new(FakeProcedures::new());
}

#[tokio::test]
async fn the_fake_answers_through_the_trait_object() {
    let fake = FakeProcedures::new().on_balance(|args| {
        Ok(Balance {
            account: args.args.account.clone(),
            cents: 7,
        })
    });
    let procedures: Arc<dyn Procedures> = Arc::new(fake);

    let balance = procedures.balance(&balance_args()).await.expect("handled");
    assert_eq!((balance.account.as_str(), balance.cents), ("main", 7));
}

#[tokio::test]
async fn a_procedure_without_a_handler_is_unimplemented() {
    let fake = FakeProcedures::new().on_balance(|_| {
        Ok(Balance {
            account: String::new(),
            cents: 0,
        })
    });
    let args = procedures::pay_invoice::Args {
        args: PayInvoiceArgs {
            invoiceId: "inv-1".to_owned(),
            amountCents: 1,
        },
    };
    let error = Procedures::pay_invoice(&fake, &args)
        .await
        .expect_err("no handler");
    match error {
        ClientError::Remote { error, .. } => {
            assert_eq!(error.expect("envelope").code, "unimplemented")
        }
        other => panic!("expected the unimplemented error, got {other:?}"),
    }
}

#[tokio::test]
async fn the_real_client_implements_the_trait() {
    let service = service().await;
    let session = service.session(Authentication::STALE_PASSWORD);
    let client = rest_client(&service.base_url, &session.device);
    let procedures = client.procedures();
    let procedures: &dyn Procedures = &procedures;

    let balance = procedures.balance(&balance_args()).await.expect("served");
    assert_eq!(balance.cents, 12_500);
}
