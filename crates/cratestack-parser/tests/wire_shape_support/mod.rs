//! Schemas that the real parser refuses today, made by hand for the test of the
//! wire shape.
//!
//! The vectors of the format name attributes that the parser does not accept yet
//! (`@no_share`, `@@share`, an attribute it does not know), or take a form that it
//! refuses (`@db.SmallInt` on a type field, `@frames(signed)`, a relation with no
//! arguments). The parser is not bent for this, and no vector is left out: the
//! schema is parsed without the refused part, and the part is put into the IR
//! afterwards, where the parser would have put it. Each case is listed with the
//! parser's own error by the test that uses this module.
#![allow(dead_code)]

use cratestack_core::schema::{Attribute, Field, Schema, SourceSpan};
use regex::Regex;

/// Where a moved attribute goes.
#[derive(Debug, Clone)]
pub enum Owner {
    Model(String),
    Type(String),
    Procedure(String),
}

#[derive(Debug, Clone)]
pub struct Moved {
    pub owner: Owner,
    /// `None`: the attribute is on the declaration itself.
    pub field: Option<String>,
    pub raw: String,
}

/// What the parser refuses, by the name of the attribute.
fn refused(raw: &str) -> bool {
    let name = raw.split(['(', ' ']).next().unwrap_or(raw);
    matches!(
        name,
        "@no_share" | "@@no_share" | "@share" | "@@share" | "@foo" | "@db.SmallInt"
    ) || raw == "@frames(signed)"
}

/// The schema without the refused attributes, and where each one stood.
pub fn strip(source: &str) -> (String, Vec<Moved>) {
    let token = Regex::new(r"@@?[A-Za-z_][A-Za-z0-9_.]*(\([^)]*\))?").expect("a pattern");
    let (mut out, mut moved) = (Vec::new(), Vec::new());
    let mut owner: Option<Owner> = None;
    for line in source.lines() {
        let t = line.trim();
        let word = |prefix: &str| {
            t.strip_prefix(prefix)
                .map(|rest| rest.split(['{', '(', ' ']).next().unwrap_or("").to_owned())
        };
        if let Some(n) = word("model ") {
            owner = Some(Owner::Model(n));
        } else if let Some(n) = word("type ") {
            owner = Some(Owner::Type(n));
        } else if let Some(n) = word("subscription procedure ").or_else(|| word("procedure ")) {
            owner = Some(Owner::Procedure(n));
        } else if t.starts_with('}') {
            owner = None;
        }
        let Some(o) = owner.clone() else {
            out.push(line.to_owned());
            continue;
        };
        let is_declaration = ["model ", "type ", "procedure ", "subscription procedure "]
            .iter()
            .any(|p| t.starts_with(p));
        if is_declaration || t.is_empty() || t == "}" {
            out.push(line.to_owned());
            continue;
        }
        // A line of attributes alone: on the model (`@@`) or on the procedure (`@`).
        let alone = t.starts_with('@');
        let field = (!alone).then(|| t.split_whitespace().next().unwrap_or("").to_owned());
        let mut kept = line.to_owned();
        for m in token.find_iter(line) {
            if refused(m.as_str()) {
                moved.push(Moved {
                    owner: o.clone(),
                    field: field.clone(),
                    raw: m.as_str().to_owned(),
                });
                kept = kept.replacen(m.as_str(), "", 1);
            }
        }
        if !kept.trim().is_empty() {
            out.push(kept.trim_end().to_owned());
        }
    }
    (out.join("\n"), moved)
}

fn attribute(raw: &str) -> Attribute {
    Attribute {
        raw: raw.to_owned(),
        span: SourceSpan {
            start: 0,
            end: 0,
            line: 0,
        },
    }
}

fn field_of<'a>(schema: &'a mut Schema, owner: &Owner, name: &str) -> Option<&'a mut Field> {
    let fields = match owner {
        Owner::Model(m) => &mut schema.models.iter_mut().find(|x| &x.name == m)?.fields,
        Owner::Type(t) => &mut schema.types.iter_mut().find(|x| &x.name == t)?.fields,
        Owner::Procedure(_) => return None,
    };
    fields.iter_mut().find(|f| f.name == name)
}

/// Puts the attributes back, where the parser would have put them.
pub fn restore(schema: &mut Schema, moved: &[Moved]) {
    for m in moved {
        let a = attribute(&m.raw);
        match (&m.owner, &m.field) {
            (owner, Some(f)) => {
                let field = field_of(schema, owner, f).expect("the field of a vector");
                if m.raw == "@db.SmallInt" {
                    // The parser records the width on the type as well.
                    field.ty.int_args = vec![16];
                }
                field.attributes.push(a);
            }
            (Owner::Model(name), None) => {
                schema
                    .models
                    .iter_mut()
                    .find(|x| &x.name == name)
                    .expect("a model")
                    .attributes
                    .push(a);
            }
            (Owner::Procedure(name), None) => {
                let all = schema
                    .procedures
                    .iter_mut()
                    .chain(schema.subscription_procedures.iter_mut());
                all.into_iter()
                    .find(|p| &p.name == name)
                    .expect("a procedure")
                    .attributes
                    .push(a);
            }
            (Owner::Type(_), None) => unreachable!("a type has no attributes"),
        }
    }
}

/// Sets the attributes of one field to exactly these.
pub fn set_attributes(schema: &mut Schema, model: &str, field: &str, raws: &[&str]) {
    let f = field_of(schema, &Owner::Model(model.to_owned()), field).expect("a field");
    f.attributes = raws.iter().map(|r| attribute(r)).collect();
}
