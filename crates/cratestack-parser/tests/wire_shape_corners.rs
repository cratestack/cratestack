//! Corners of the wire shape that the vectors of the format do not cover: fields
//! that no body carries (`@server_only`, and the create input without what the
//! database fills in), the update and delete inputs, the REST operations of a model,
//! a mixin, `Geography` and `Geometry`, `@api_version` and `@frames(unsigned)`.
//!
//! The texts below are written by hand from the rules of the format, not taken from
//! the output of the code: a test that copied the output would agree with any bug.

use cratestack_core::wire_shape;

const FIELDS: &str = r#"  @use(Stamped)
  id Int @id
  title String
  note String?
  secret String @server_only
  created DateTime @readonly
  rev Int @version
  area Geography(Polygon, 4326)?
  spot Geometry(Point, 4326)
"#;

fn source(transport: &str) -> String {
    format!(
        "{transport}\nextension postgis {{\n}}\n\nmixin Stamped {{\n  stamp DateTime\n}}\n\nmodel Doc {{\n{FIELDS}}}\n"
    )
}

/// The row of `Doc` as an answer carries it: every field of the wire, by name.
const ROW: &str = r#"[[["area",["opt","Geography"]],["created","DateTime"],["id","Int"],["note",["opt","String"]],["rev","Int"],["spot","Geometry"],["stamp","DateTime"],["title","String"]],[]]"#;
const PATCH: &str = r#"[[["area",["patch",["opt","Geography"]]],["note",["patch",["opt","String"]]],["spot",["patch","Geometry"]],["stamp",["patch","DateTime"]],["title",["patch","String"]]],[]]"#;
const CREATE: &str = r#"[[["area",["opt","Geography"]],["id","Int"],["note",["opt","String"]],["spot","Geometry"],["stamp","DateTime"],["title","String"]],[]]"#;

fn shape(source: &str, key: &str) -> String {
    let schema = cratestack_parser::parse_schema(source).expect("the schema parses");
    wire_shape(&schema, key).expect("a shape").canonical
}

fn key_with(source: &str, prefix: &str) -> String {
    let schema = cratestack_parser::parse_schema(source).expect("the schema parses");
    let keys = cratestack_core::op_keys(&schema);
    keys.into_iter()
        .find(|k| k.starts_with(prefix))
        .expect("an op")
}

#[test]
fn the_create_input_leaves_out_what_the_database_fills_in_and_the_row_what_only_the_server_knows() {
    let want = format!(
        r#"{{"key":"model.Doc.create","kind":"unary","request":["struct",0],"response":["model",1],"selectable":false,"structs":[{CREATE},{ROW}]}}"#
    );
    assert_eq!(shape(&source("transport rpc"), "model.Doc.create"), want);
}

#[test]
fn an_update_holds_the_id_and_a_patch_of_every_field_that_may_change() {
    let want = format!(
        r#"{{"key":"model.Doc.update","kind":"unary","request":["struct",0],"response":["model",2],"selectable":false,"structs":[[[["id","Int"],["patch",["struct",1]]],[]],{PATCH},{ROW}]}}"#
    );
    assert_eq!(shape(&source("transport rpc"), "model.Doc.update"), want);
}

#[test]
fn a_delete_holds_only_the_id_and_answers_the_row() {
    let want = format!(
        r#"{{"key":"model.Doc.delete","kind":"unary","request":["struct",0],"response":["model",1],"selectable":false,"structs":[[[["id","Int"]],[]],{ROW}]}}"#
    );
    assert_eq!(shape(&source("transport rpc"), "model.Doc.delete"), want);
}

#[test]
fn on_rest_a_delete_has_no_request_and_an_update_is_the_patch_itself() {
    let rest = source("transport rest");
    let delete = key_with(&rest, "DELETE ");
    let want = format!(
        r#"{{"key":"{delete}","kind":"unary","request":null,"response":["model",0],"selectable":false,"structs":[{ROW}]}}"#
    );
    assert_eq!(shape(&rest, &delete), want);
    let update = key_with(&rest, "PATCH ");
    let want = format!(
        r#"{{"key":"{update}","kind":"unary","request":["struct",0],"response":["model",1],"selectable":false,"structs":[{PATCH},{ROW}]}}"#
    );
    assert_eq!(shape(&rest, &update), want);
    let create = key_with(&rest, "POST ");
    let want = format!(
        r#"{{"key":"{create}","kind":"unary","request":["struct",0],"response":["model",1],"selectable":false,"structs":[{CREATE},{ROW}]}}"#
    );
    assert_eq!(shape(&rest, &create), want);
}

const PROCEDURES: &str = r#"
type T {
  a Int
}

subscription procedure s(): T
  @frames(unsigned)

procedure g(): Boolean
  @api_version("v2")
"#;

#[test]
fn an_unsigned_subscription_says_so_and_answers_one_item() {
    let want = r#"{"key":"GET /$procs/s","kind":"subscription-unsigned","request":["struct",0],"response":["struct",1],"selectable":false,"structs":[[[],[]],[[["a","Int"]],[]]]}"#;
    assert_eq!(shape(PROCEDURES, "GET /$procs/s"), want);
}

#[test]
fn an_api_version_is_in_the_key_and_in_no_other_place() {
    let want = r#"{"key":"POST /v2/$procs/g","kind":"unary","request":["struct",0],"response":"Boolean","selectable":false,"structs":[[[],[]]]}"#;
    assert_eq!(shape(PROCEDURES, "POST /v2/$procs/g"), want);
}
