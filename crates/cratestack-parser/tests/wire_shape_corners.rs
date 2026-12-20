//! Corners of the wire shape that the vectors of the format do not cover: fields
//! that no body carries (`@server_only`, and the create input without what the
//! database fills in), the update and delete inputs, the REST operations of a model,
//! a mixin, `Geography` and `Geometry`, `@api_version` and `@frames(unsigned)`.
//!
//! The texts below are written by hand from the rules of the format, not taken from
//! the output of the code: a test that copied the output would agree with any bug.

use cratestack_core::{wire_shape, wire_shapes};

mod wire_shape_support;
use wire_shape_support::{Moved, Owner, restore};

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

/// The same framework type twice is two structs with equal fields, and one
/// declared type used twice is one struct.
#[test]
fn each_place_gets_its_own_framework_struct_and_a_declared_type_is_one() {
    let source = "transport rpc\ntype X {\n  a Int\n}\n\
        procedure f(p: PageInput, q: PageInput, x: X, y: X): Boolean\n";
    let want = r#"{"key":"procedure.f","kind":"unary","request":["struct",0],"response":"Boolean","selectable":false,"structs":[[[["p",["struct",1]],["q",["struct",2]],["x",["struct",3]],["y",["struct",3]]],[]],[[["limit",["opt","Int"]],["offset",["opt","Int"]]],[]],[[["limit",["opt","Int"]],["offset",["opt","Int"]]],[]],[[["a","Int"]],[]]]}"#;
    assert_eq!(shape(source, "procedure.f"), want);
}

const RELATED: &str = "transport rpc\nmodel A {\n  id Int @id\n  b B @relation(fields: [id], references: [id])\n}\n\
    model B {\n  id Int @id\n}\n";

fn unreviewed_of(key: &str) -> Vec<String> {
    let mut schema = cratestack_parser::parse_schema(RELATED).expect("parses");
    // An attribute that the parser accepts and nobody judged does not exist (a test says
    // so), so one is put into the IR, on the relation `b` of `A`.
    let moved = Moved {
        owner: Owner::Model("A".into()),
        field: Some("b".into()),
        raw: "@foo".into(),
    };
    restore(&mut schema, &[moved]);
    let text = wire_shape(&schema, key).expect("a shape").canonical;
    let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    value["unreviewed"].as_array().map_or(Vec::new(), |a| {
        a.iter()
            .filter_map(|x| x.as_str().map(str::to_owned))
            .collect()
    })
}

/// A relation is in the shape only when the answer can be cut down, so only then do
/// its attributes count.
#[test]
fn the_attributes_of_a_relation_count_only_where_the_relation_is_listed() {
    assert_eq!(unreviewed_of("model.A.get"), ["@foo"]);
    assert_eq!(unreviewed_of("model.A.list"), ["@foo"]);
    assert!(unreviewed_of("model.A.create").is_empty());
    assert!(unreviewed_of("model.A.update").is_empty());
    assert!(unreviewed_of("model.A.delete").is_empty());
}

#[test]
fn a_subscribe_has_its_own_request_also_on_rest() {
    let source = "transport rest\nmodel Doc {\n  id Int @id\n  title String\n\
        \n  @@allow(\"read\", auth() != null)\n  @@emit(created, updated, deleted)\n  @@subscribe\n}\n";
    let key = key_with(source, "GET /docs/$subscribe").to_owned();
    assert!(key.ends_with("/$subscribe"), "{key}");
    let want = format!(
        r#"{{"key":"{key}","kind":"subscription","request":["struct",0],"response":["struct",2],"selectable":true,"structs":[[[["fields",["opt",["list","String"]]],["filters",["list",["struct",1]]],["operations",["opt",["list","String"]]],["or",["opt","String"]],["where",["opt","String"]]],[]],[[["key","String"],["value","String"]],[]],[[["data",["model",3]],["event_id","Uuid"],["matches","Boolean"],["occurred_at","DateTime"],["operation",["enum",["Created","Deleted","Updated"]]]],[]],[[["id","Int"],["title","String"]],[]]]}}"#
    );
    assert_eq!(shape(source, &key), want);
}

#[test]
fn a_model_with_a_composite_key_has_no_shape_for_any_of_its_operations_on_either_transport() {
    for transport in ["transport rpc", "transport rest"] {
        let source = format!("{transport}\nmodel Pair {{\n  a Int\n  b Int\n  @@id([a, b])\n}}\n");
        let schema = cratestack_parser::parse_schema(&source).expect("parses");
        let all = wire_shapes(&schema);
        assert_eq!(all.len(), 5, "{transport}");
        for (key, made) in all {
            let e = made.expect_err(&key).to_string();
            assert!(
                e.contains("composite keys are not covered yet"),
                "{key}: {e}"
            );
        }
    }
}
