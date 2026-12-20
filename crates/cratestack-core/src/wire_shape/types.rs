//! The type of a field or an argument as a node: scalars, enums, and the types
//! that CrateStack owns.

use super::build::Builder;
use super::node::Node;
use super::{WireShapeError, unknown};
use crate::schema::{TypeArity, TypeRef};

/// The scalars that a shape names as they are written.
const SCALARS: &[&str] = &[
    "String",
    "Cuid",
    "Int",
    "BigInt",
    "Float",
    "Boolean",
    "DateTime",
    "Decimal",
    "Json",
    "Bytes",
    "Uuid",
    "Geography",
    "Geometry",
];
/// The types a `where` of a `FindMany` has a filter for, besides enums.

impl<'a> Builder<'a> {
    pub(super) fn ref_(&mut self, ty: &'a TypeRef, item: bool) -> Result<Node, WireShapeError> {
        let base = self.base(ty)?;
        Ok(match ty.arity {
            TypeArity::Optional => base.opt(),
            TypeArity::List if !item => base.list(),
            _ => base,
        })
    }

    pub(super) fn base(&mut self, ty: &'a TypeRef) -> Result<Node, WireShapeError> {
        let name = ty.name.as_str();
        let size = ty.int_args.first().copied();
        match (name, size) {
            ("Vector", Some(n)) => return Ok(Node::Vector(n)),
            ("Int", Some(n)) => return Ok(Node::Int(n)),
            _ => {}
        }
        if let Some(s) = SCALARS.iter().find(|s| **s == name) {
            return Ok(Node::Scalar(s));
        }
        if let Some(e) = self.schema.enums.iter().find(|e| e.name == name) {
            return Ok(enumeration(e));
        }
        match name {
            "Page" | "CursorPage" => {
                let item = self.ref_(generic(ty)?, false)?;
                Ok(self.page(name == "CursorPage", item))
            }
            "PageInput" => {
                let fields = vec![
                    ("limit", Node::Scalar("Int").opt()),
                    ("offset", Node::Scalar("Int").opt()),
                ];
                Ok(Node::Struct(self.anonymous(fields)))
            }
            "CursorPageInput" => {
                let fields = vec![
                    ("cursor", Node::Scalar("String").opt()),
                    ("limit", Node::Scalar("Int").opt()),
                ];
                Ok(Node::Struct(self.anonymous(fields)))
            }
            "FindMany" => self.find_many(&generic(ty)?.name),
            _ => self.struct_(name),
        }
    }
}

fn generic(ty: &TypeRef) -> Result<&TypeRef, WireShapeError> {
    ty.generic_args.first().ok_or_else(|| unknown(&ty.name))
}

fn enumeration(e: &crate::schema::EnumDecl) -> Node {
    if e.open {
        return Node::EnumOpen;
    }
    let numbers: Option<Vec<i64>> = e.variants.iter().map(|v| v.ordinal).collect();
    match numbers {
        Some(numbers) if !numbers.is_empty() => {
            let mut pairs: Vec<(i64, String)> = numbers
                .into_iter()
                .zip(e.variants.iter().map(|v| v.name.clone()))
                .collect();
            pairs.sort();
            Node::EnumNumbered(pairs)
        }
        _ => {
            let mut names: Vec<String> = e.variants.iter().map(|v| v.name.clone()).collect();
            names.sort();
            Node::EnumNames(names)
        }
    }
}
