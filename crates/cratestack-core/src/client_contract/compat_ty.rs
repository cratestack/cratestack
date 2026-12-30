//! When a type may stand where another stood (see `compat`).

use super::owned::{Closure, TypeRef};

/// `old` is required and `new` is the same type, optional.
pub(super) fn widens(old: &TypeRef, new: &TypeRef) -> bool {
    old.arity == "required"
        && new.arity == "optional"
        && old.name == new.name
        && old.generic_args == new.generic_args
        && old.ident_args == new.ident_args
        && old.int_args == new.int_args
}

/// `new` is `old`, or a text that became a type whose text it was: a `String`
/// that is now a `Uuid`, a `DateTime` or an enum of `closure` (the new side's)
/// without numbers, at any depth of a list or a `Page`. Each reads the old
/// text, and a server writes it as text for the old contract
/// (`KeyTables::add_locked_contract`; an enum's name is a text already). A
/// value that is no such text is refused by the decoder and never changes its
/// meaning.
pub(super) fn reads_as(old: &TypeRef, new: &TypeRef, closure: &Closure) -> bool {
    old.arity == new.arity
        && old.ident_args == new.ident_args
        && old.int_args == new.int_args
        && (old.name == new.name || is_retyped_text(old, new, closure))
        && old.generic_args.len() == new.generic_args.len()
        && old
            .generic_args
            .iter()
            .zip(&new.generic_args)
            .all(|(old, new)| reads_as(old, new, closure))
}

fn is_retyped_text(old: &TypeRef, new: &TypeRef, closure: &Closure) -> bool {
    // An ordinal enum travels as its numbers, which are no text.
    let named = |name: &str| {
        let mut enums = closure.enums.iter();
        enums.any(|e| e.name == name && e.ordinals.is_none())
    };
    old.name == "String" && (matches!(new.name.as_str(), "Uuid" | "DateTime") || named(&new.name))
}
