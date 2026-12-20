//! `@items(max: n)` in the generated code: where the count is checked
//! relative to the items, and which declarations it makes validating. The
//! behaviour on the wire is `cratestack-api/tests/type_validators_{rest,rpc}.rs`
//! and `cratestack-pg/tests/items_validator_model.rs`.

use super::tests_fixture::validating;
use super::{generate_input_validate_body, generate_type_validate_impl};

const SCHEMA: &str = r#"
datasource db {
  provider = "postgresql"
  url = env("DATABASE_URL")
}

model Basket {
  id Int @id
  labels String[] @items(max: 5)

  @@allow("read", auth() != null)
}

type Line {
  notes String[] @items(max: 2)
}

type Cart {
  lines Line[] @items(max: 3)
}

type Plain {
  words String[]
}

procedure fill(args: Cart): Cart
  @allow(true)

procedure plain(args: Plain): Plain
  @allow(true)

subscription procedure ticks(args: Cart): Line
  @allow(true)
"#;

fn schema() -> cratestack_core::Schema {
    cratestack_parser::parse_schema(SCHEMA).expect("fixture parses")
}

/// A type whose only validator is `@items` is validating, and so is the type
/// that holds it; a list with no limit is not.
#[test]
fn a_list_limit_makes_its_type_and_the_types_holding_it_validating() {
    let schema = schema();
    assert_eq!(
        validating(&schema).names(),
        ["Basket", "Cart", "Line"],
        "`Plain` has a list but no limit"
    );
}

/// The count is checked before the first item is visited: a list over its
/// limit is refused without recursing into any element.
#[test]
fn the_count_is_checked_before_the_items_are_visited() {
    let schema = schema();
    let validating = validating(&schema);
    let ty = schema.types.iter().find(|t| t.name == "Cart").unwrap();
    let body = generate_type_validate_impl(ty, &validating).to_string();
    let count = body.find("validate_items").expect("count check");
    let items = body.find("item . validate_at").expect("element check");
    assert!(count < items, "{body}");
    assert!(body.contains("path . field (\"lines\")"), "{body}");
    assert!(body.contains("3usize"), "{body}");
}

#[test]
fn a_model_input_checks_the_count_and_an_update_only_when_the_list_is_sent() {
    let schema = schema();
    let basket = schema.models.iter().find(|m| m.name == "Basket").unwrap();
    let fields: Vec<_> = basket.fields.iter().collect();
    let create = generate_input_validate_body(&fields, false)
        .expect("a validator")
        .to_string();
    assert!(
        create.contains("validate_items (\"labels\" , value . len () , 5usize)"),
        "{create}"
    );
    let update = generate_input_validate_body(&fields, true)
        .expect("a validator")
        .to_string();
    assert!(
        update.contains("if let Some (value) = self . labels . as_ref ()"),
        "{update}"
    );
}

/// A `subscription procedure` shares a procedure's module, so its `Args`
/// carries the limit and its `authorize_with_db` (which the feed opens
/// through, `transport/subscription_module/procedure_feed.rs`) validates
/// them first.
#[test]
fn a_subscription_procedures_arguments_check_the_limit_before_policy() {
    let schema = schema();
    let validating = validating(&schema);
    let procedure = &schema.subscription_procedures[0];
    let tokens = crate::procedure::generate_procedure_module(
        procedure,
        &schema.models,
        &schema.types,
        &Default::default(),
        None,
        &validating,
    )
    .expect("module generates")
    .to_string();
    assert!(tokens.contains("fn validate_fields"), "{tokens}");
    let validate = tokens.find("validate_fields (args)").expect("validates");
    let authorize = tokens
        .find("authorize_validated_with_db")
        .expect("authorizes");
    assert!(validate < authorize, "{tokens}");
}
