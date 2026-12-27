//! Struct indexes moved up by the place a contract's structs got in the table,
//! and whether a contract names a `Uuid`.

use serde_json::Value;

use super::tables::{KeyNode, KeyStruct};

pub(super) fn shift_struct(s: KeyStruct, by: u32) -> KeyStruct {
    KeyStruct {
        fields: s
            .fields
            .into_iter()
            .map(|(name, node)| (name, node.shifted(by)))
            .collect(),
    }
}

/// Whether `stored` is `local` with every index moved up by `by`.
pub(super) fn same_shifted(local: &KeyStruct, stored: &KeyStruct, by: u32) -> bool {
    local.fields.len() == stored.fields.len()
        && local
            .fields
            .iter()
            .zip(&stored.fields)
            .all(|((a, na), (b, nb))| a == b && node_shifted_eq(na, nb, by))
}

fn node_shifted_eq(local: &KeyNode, stored: &KeyNode, by: u32) -> bool {
    match (local, stored) {
        (KeyNode::Opaque, KeyNode::Opaque) | (KeyNode::Text, KeyNode::Text) => true,
        (KeyNode::Struct(a), KeyNode::Struct(b)) => a + by == *b,
        (KeyNode::List(a), KeyNode::List(b)) | (KeyNode::Page(a), KeyNode::Page(b)) => {
            node_shifted_eq(a, b, by)
        }
        _ => false,
    }
}

/// Whether the canonical `contract` names a `Uuid` anywhere.
pub(super) fn names_uuid(contract: &Value) -> bool {
    match contract {
        Value::Object(map) => {
            map.get("name").and_then(Value::as_str) == Some("Uuid") || map.values().any(names_uuid)
        }
        Value::Array(items) => items.iter().any(names_uuid),
        _ => false,
    }
}
