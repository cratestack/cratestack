//! Which attributes the shape reads, which it drops, and which it reports.
//!
//! Read: their effect is in the shape. Dropped: no effect on the bytes, on
//! the reviewed list of the op contract and a few more. Any other, also one
//! that is added later, goes into `unreviewed` and so moves the digest: a new
//! attribute is loud until a person has looked at it.

use crate::client_contract::attrs::DROPPED_ATTRIBUTES;
use crate::schema::Attribute;
use crate::schema_identity::members::attributes as normalized;

/// The attributes that the derivation reads.
const READ: &[&str] = &[
    "@id",
    "@default",
    "@relation",
    "@computed",
    "@readonly",
    "@version",
    "@identity",
    "@generated",
    "@server_only",
    "@db.SmallInt",
    "@db.Integer",
    "@@paged",
    "@@id",
    "@@open",
    "@stream",
    "@frames",
    "@api_version",
    "@no_share",
    "@@no_share",
];

/// Dropped on top of the op contract's list. Each is judged by one question: does
/// it change a byte of a body?
const ALSO_DROPPED: &[&str] = &[
    // Only limits later edits of the schema.
    "@@reserved",
    // Say whether an answer may share a value between rows: a decision of the
    // schema's author, and no byte of its own.
    "@share",
    "@@share",
    // A maximum that is only checked, after the whole body was read.
    "@items",
    // The HTTP status of a REST answer, in a header: the body is the same.
    "@status",
    // Lifted out of the attributes by the parser before anything reads them, so
    // they never arrive here; named so that the list of the parser is covered.
    "@mcp",
    "@@mcp",
];

/// What an attribute does to the shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AttributeEffect {
    /// It changes how a body is read: the derivation reads it.
    Read,
    /// It changes no byte of a body: the shape leaves it out.
    Dropped,
    /// Nobody has judged it. The shape lists it under `unreviewed`, so that it
    /// moves the digest until a person has looked at it.
    Reported,
}

/// What the attribute with this name (its sigil included, no arguments) does to
/// the shape. The parser's own list of attributes is checked against this by a
/// test, so a new attribute has to be judged here.
pub fn attribute_effect(name: &str) -> AttributeEffect {
    if READ.contains(&name) {
        AttributeEffect::Read
    } else if ALSO_DROPPED.contains(&name)
        || DROPPED_ATTRIBUTES
            .iter()
            .any(|(dropped, _)| *dropped == name)
    {
        AttributeEffect::Dropped
    } else {
        AttributeEffect::Reported
    }
}

/// The name of an attribute with its sigil, dots included (`@db.SmallInt`).
pub(super) fn name(raw: &str) -> &str {
    let end = raw
        .find(|c: char| !(c == '@' || c == '_' || c == '.' || c.is_ascii_alphanumeric()))
        .unwrap_or(raw.len());
    &raw[..end]
}

/// Whether one of `attrs` has this name.
pub(super) fn has(attrs: &[Attribute], wanted: &str) -> bool {
    attrs.iter().any(|a| name(&a.raw) == wanted)
}

/// Whether one of `attrs` has one of these names.
pub(super) fn has_any(attrs: &[Attribute], wanted: &[&str]) -> bool {
    wanted.iter().any(|w| has(attrs, w))
}

/// The attributes that are on no list, as the op contract writes them.
pub(super) fn unreviewed(attrs: &[Attribute]) -> Vec<String> {
    let loud: Vec<Attribute> = attrs
        .iter()
        .filter(|a| attribute_effect(name(&a.raw)) == AttributeEffect::Reported)
        .cloned()
        .collect();
    normalized(&loud)
}

/// Whether an attribute is the `@frames(unsigned)` of a subscription.
pub(super) fn frames_unsigned(attrs: &[Attribute]) -> bool {
    attrs
        .iter()
        .any(|a| name(&a.raw) == "@frames" && a.raw.contains("unsigned"))
}
