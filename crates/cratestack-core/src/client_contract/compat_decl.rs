//! The declaration half of the classifier (see `compat`): every model,
//! type, view and enum of the old closure, judged by the directions it is
//! reachable in.

use super::attrs::attribute_name;
use super::compat_enum::enum_decl;
use super::compat_op::{Directions, attributes, show};
use super::compat_ty::{reads_as, widens};
use super::owned::{Closure, Decl, Field, Kind, OpContract};

pub(super) fn closure(old: &OpContract, new: &OpContract, reasons: &mut Vec<String>) {
    let dirs = Directions::new(old, new);
    for kind in Kind::ALL {
        for was in old.closure.decls(kind) {
            match new.closure.decls(kind).iter().find(|d| d.name == was.name) {
                Some(now) => decl(
                    kind,
                    was,
                    now,
                    &dirs,
                    (old.model.as_deref(), &new.closure),
                    reasons,
                ),
                None => reasons.push(format!(
                    "the {} `{}` left the op's contract",
                    kind.word(),
                    was.name
                )),
            }
        }
    }
    for was in &old.closure.enums {
        match new.closure.enums.iter().find(|e| e.name == was.name) {
            Some(now) => enum_decl(was, now, &dirs, reasons),
            None => reasons.push(format!("the enum `{}` left the op's contract", was.name)),
        }
    }
}

fn decl(
    kind: Kind,
    old: &Decl,
    new: &Decl,
    dirs: &Directions,
    (op_model, closure): (Option<&str>, &Closure),
    reasons: &mut Vec<String>,
) {
    let name = format!("{} `{}`", kind.word(), old.name);
    attributes(&name, &old.attributes, &new.attributes, reasons);
    for was in &old.fields {
        let at = format!("`{}.{}`", old.name, was.name);
        match new.fields.iter().find(|f| f.name == was.name) {
            Some(now) => {
                let same = match kind {
                    // A model's field is also a column and a filter (`id__startsWith`).
                    Kind::Model | Kind::View => was.ty == now.ty,
                    Kind::Type => reads_as(&was.ty, &now.ty, closure),
                };
                field(&at, was, now, same, dirs.input_only(&old.name), reasons);
            }
            None => reasons.push(format!(
                "{at} was removed: an old peer still sends or reads it"
            )),
        }
    }
    for added in new
        .fields
        .iter()
        .filter(|n| old.fields.iter().all(|o| o.name != n.name))
    {
        // `@default` is honoured only by a model's own create input, which
        // leaves the field out; a `type`, or a model reached as a procedure
        // argument, decodes it as required and fails on the old message.
        let defaulted = matches!(kind, Kind::Model)
            && op_model == Some(old.name.as_str())
            && added
                .attributes
                .iter()
                .any(|a| attribute_name(a) == "@default");
        let admissible = dirs.output_only(&old.name) || added.ty.arity == "optional" || defaulted;
        if !admissible {
            reasons.push(format!(
                "the new field `{}.{}` is {} and is neither optional nor `@default` on the op's own model: an old client cannot send it",
                old.name,
                added.name,
                show(&added.ty)
            ));
        }
    }
}

fn field(
    at: &str,
    old: &Field,
    new: &Field,
    same: bool,
    input_only: bool,
    reasons: &mut Vec<String>,
) {
    if !same && !(input_only && widens(&old.ty, &new.ty)) {
        reasons.push(format!(
            "{at} changed from {} to {}",
            show(&old.ty),
            show(&new.ty)
        ));
    }
    attributes(at, &old.attributes, &new.attributes, reasons);
}

/// An answer in a `CursorPage` keeps its names, so no key table says where
/// its texts are, and a new `Uuid` would reach an old client as bytes.
pub(super) fn cursor_page(old: &OpContract, new: &OpContract, reasons: &mut Vec<String>) {
    let (old, new) = (type_names(old), type_names(new));
    let count = |names: &[&str], name: &str| names.iter().filter(|n| **n == name).count();
    if old.contains(&"CursorPage") && count(&new, "Uuid") > count(&old, "Uuid") {
        reasons.push(
            "a new `Uuid` in an op that names `CursorPage`: an old client would read bytes as text"
                .to_owned(),
        );
    }
}

/// Every type name of the op: its arguments, its return type, its fields.
fn type_names(op: &OpContract) -> Vec<&str> {
    let mut names = Vec::new();
    if let Some(procedure) = &op.procedure {
        procedure.args.iter().for_each(|a| a.ty.names(&mut names));
        procedure.return_type.names(&mut names);
    }
    for kind in Kind::ALL {
        for field in op.closure.decls(kind).iter().flat_map(|d| &d.fields) {
            field.ty.names(&mut names);
        }
    }
    names
}
