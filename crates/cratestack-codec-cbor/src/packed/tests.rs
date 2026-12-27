//! The bridge against the format's own vectors and against serde types.

use cratestack_core::{BigInt, CratestackCodec, DateTime};
use serde::{Deserialize, Serialize};

use super::*;
use crate::CborCodec;

const VECTORS: &str = include_str!("../../../cratestack-codec-packed/tests/vectors/vectors.json");

fn unhex(text: &str) -> Vec<u8> {
    let digit = |b: u8| (b as char).to_digit(16).unwrap() as u8;
    let (pairs, _) = text.as_bytes().as_chunks::<2>();
    pairs
        .iter()
        .map(|p| digit(p[0]) * 16 + digit(p[1]))
        .collect()
}

/// Packed to named and back gives the same bytes, for every single body among
/// the vectors: every type, wrapper, selection and relation the format has.
#[test]
fn every_vector_survives_the_trip_through_named_cbor() {
    let all: serde_json::Value = serde_json::from_str(VECTORS).unwrap();
    let limits = Limits::default();
    let (mut requests, mut answers) = (0, 0);
    for vector in all["vectors"].as_array().unwrap() {
        let id = vector["id"].as_str().unwrap();
        let side = vector["side"].as_str().unwrap();
        let bytes = unhex(vector["hex"].as_str().unwrap());
        let shapes = vector["shapes"].as_array().unwrap();
        let shape = Shape::from_canonical(shapes[0]["canonical"].as_str().unwrap()).unwrap();
        match side {
            "request" => {
                let named = unpack_request(&shape, &bytes, &limits)
                    .unwrap_or_else(|e| panic!("{id}: {}", e.reason));
                let again = pack_request(&shape, &named, &limits)
                    .unwrap_or_else(|e| panic!("{id}: {:?}", e.detail()));
                assert_eq!(again, bytes, "{id}");
                requests += 1;
            }
            "answer" => {
                let named = unpack_answer(&shape, &bytes, &limits)
                    .unwrap_or_else(|e| panic!("{id}: {:?}", e.detail()));
                let again = pack_answer(&shape, &named, &limits)
                    .unwrap_or_else(|e| panic!("{id}: {:?}", e.detail()));
                assert_eq!(again, bytes, "{id}");
                answers += 1;
            }
            _ => {}
        }
    }
    assert!(requests > 5 && answers > 5, "{requests} {answers}");
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Row {
    title: String,
    id: serde_bytes_id::Id,
    at: DateTime,
    amount: BigInt,
    state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    tags: Vec<String>,
}

/// 16 bytes the way `uuid::Uuid` serializes in a binary format.
mod serde_bytes_id {
    #[derive(Debug, PartialEq)]
    pub struct Id(pub [u8; 16]);
    impl serde::Serialize for Id {
        fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            s.serialize_bytes(&self.0)
        }
    }
    impl<'de> serde::Deserialize<'de> for Id {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            let bytes = <&[u8]>::deserialize(d)?;
            Ok(Self(bytes.try_into().map_err(serde::de::Error::custom)?))
        }
    }
}

const ROWS: &str = r#"{"key":"POST /$procs/rows","kind":"sequence","request":["struct",0],"response":["list",["struct",1]],"selectable":false,"structs":[[[["after",["opt","Uuid"]]],[]],[[["amount","BigInt"],["at","DateTime"],["id","Uuid"],["note",["opt","String"]],["state",["enum",["done","open"]]],["tags",["list","String"]],["title","String"]],[]]]}"#;

fn rows() -> Vec<Row> {
    let row = |n: u8| Row {
        title: format!("Row {n}"),
        id: serde_bytes_id::Id([n; 16]),
        at: DateTime::from_unix(1_800_000_000 + i64::from(n), 0).unwrap(),
        amount: BigInt::from(-9_000_000_000_i64),
        state: "open".to_owned(),
        note: (n == 1).then(|| "x".to_owned()),
        tags: vec!["a".to_owned(); usize::from(n)],
    };
    vec![row(1), row(2), row(3)]
}

#[test]
fn an_answer_of_serde_rows_comes_back_equal_and_smaller() {
    let (shape, limits) = (Shape::from_canonical(ROWS).unwrap(), Limits::default());
    let named = CborCodec.encode(&rows()).unwrap();
    let packed = pack_answer(&shape, &named, &limits).unwrap();
    assert!(
        packed.len() * 2 < named.len(),
        "{} {}",
        packed.len(),
        named.len()
    );
    let back = unpack_answer(&shape, &packed, &limits).unwrap();
    assert_eq!(CborCodec.decode::<Vec<Row>>(&back).unwrap(), rows());
}

#[test]
fn a_uuid_written_as_text_is_packed_as_its_16_bytes() {
    let (shape, limits) = (Shape::from_canonical(ROWS).unwrap(), Limits::default());
    let ask = serde_json::json!({ "after": "01010101-0101-0101-0101-010101010101" });
    let packed = pack_request(&shape, &CborCodec.encode(&ask).unwrap(), &limits).unwrap();
    assert_eq!(packed.len(), 17);
    // No argument and no body are the same call.
    let none = pack_request(&shape, &[], &limits).unwrap();
    assert_eq!(none, pack_request(&shape, &[0xa0], &limits).unwrap());
}

#[test]
fn a_value_that_does_not_fit_names_its_field() {
    let (shape, limits) = (Shape::from_canonical(ROWS).unwrap(), Limits::default());
    let ask = CborCodec
        .encode(&serde_json::json!({ "after": "no id" }))
        .unwrap();
    let error = pack_request(&shape, &ask, &limits).unwrap_err();
    assert!(
        error.detail().unwrap().contains("`after`"),
        "{:?}",
        error.detail()
    );
    let mut cut = rows();
    cut[1].state = "gone".to_owned();
    let error = pack_answer(&shape, &CborCodec.encode(&cut).unwrap(), &limits).unwrap_err();
    assert!(
        error.detail().unwrap().contains("`state`"),
        "{:?}",
        error.detail()
    );
}

/// A client locked when `id` was a `String` reads the hyphenated text.
#[test]
fn an_older_shape_gets_a_uuid_as_its_text() {
    let old = ROWS.replace(r#"["id","Uuid"]"#, r#"["id","String"]"#);
    let (shape, limits) = (Shape::from_canonical(&old).unwrap(), Limits::default());
    let packed = pack_answer(&shape, &CborCodec.encode(&rows()).unwrap(), &limits).unwrap();
    let named = unpack_answer(&shape, &packed, &limits).unwrap();
    let rows: Vec<serde_json::Value> = CborCodec.decode(&named).unwrap();
    assert_eq!(rows[1]["id"], "02020202-0202-0202-0202-020202020202");
}
