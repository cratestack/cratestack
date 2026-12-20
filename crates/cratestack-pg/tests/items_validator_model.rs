//! `@items(max: n)` on a model's list column, server schema. The generated
//! `validate()` of the create and update inputs is a pure function, so this
//! needs no Postgres and never skips; the transports reach it through the
//! same `input.validate()` call (`cratestack-sqlx/src/query/write/`
//! `create_exec.rs`, `update_exec.rs`, and the batch `create_item.rs`,
//! `update_item.rs`).

use cratestack::include_server_schema;
use cratestack::{CratestackError, CreateModelInput, UpdateModelInput};

include_server_schema!("tests/fixtures/items_validator_model.cstack", db = Postgres);

use cratestack_schema::{CreateBasketInput, UpdateBasketInput};

fn labels(n: usize) -> Vec<String> {
    vec!["x".to_owned(); n]
}

fn create(labels_n: usize, counts_n: usize) -> CreateBasketInput {
    CreateBasketInput {
        id: 1,
        labels: labels(labels_n),
        counts: vec![7; counts_n],
    }
}

#[test]
fn exactly_the_limit_passes_and_one_above_is_a_validation_error_naming_the_field() {
    create(3, 1).validate().expect("at the limits");
    create(0, 0).validate().expect("empty lists");

    let error = create(4, 1).validate().unwrap_err();
    assert!(
        matches!(&error, CratestackError::Validation(m)
            if m == "field 'labels' item count 4 exceeds maximum 3"),
        "{error:?}"
    );
    let error = create(3, 2).validate().unwrap_err();
    assert!(
        matches!(&error, CratestackError::Validation(m)
            if m == "field 'counts' item count 2 exceeds maximum 1"),
        "{error:?}"
    );
}

#[test]
fn an_update_checks_a_list_it_sends_and_skips_one_it_leaves_out() {
    let omitted = UpdateBasketInput {
        labels: None,
        counts: None,
    };
    omitted.validate().expect("a missing list passes");

    let at_limit = UpdateBasketInput {
        labels: Some(labels(3)),
        counts: None,
    };
    at_limit.validate().expect("exactly the limit");

    let over = UpdateBasketInput {
        labels: Some(labels(4)),
        counts: None,
    };
    let error = over.validate().unwrap_err();
    assert!(
        matches!(&error, CratestackError::Validation(m)
            if m == "field 'labels' item count 4 exceeds maximum 3"),
        "{error:?}"
    );
}
