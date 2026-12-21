//! The walk from a schema to the structs of a shape.

use std::collections::{HashMap, HashSet};

use super::attrs;
use super::node::{Node, Struct};
use super::{WireShapeError, unknown};
use crate::schema::{Attribute, Field, Schema};

/// A model, a type or a view: what a struct is made from.
#[derive(Clone, Copy)]
pub(super) struct Decl<'a> {
    pub(super) model: bool,
    pub(super) fields: &'a [Field],
    pub(super) attributes: &'a [Attribute],
}

pub(super) struct Builder<'a> {
    pub(super) schema: &'a Schema,
    pub(super) structs: Vec<Struct>,
    index: HashMap<String, usize>,
    pub(super) related: HashSet<String>,
    pub(super) unreviewed: Vec<String>,
    /// Whether the answer can be cut down, so that relations are listed.
    pub(super) relations: bool,
    /// The struct of the pairs of `include_fields`, when the request has them.
    pub(super) pair: Option<usize>,
}

/// The fields of a declaration as a peer decodes them: `@server_only` is gone,
/// and the rest are in the order of their names.
pub(super) fn wire_fields(fields: &[Field]) -> Vec<&Field> {
    let mut kept: Vec<&Field> = fields
        .iter()
        .filter(|f| !attrs::has(&f.attributes, "@server_only"))
        .collect();
    kept.sort_by(|a, b| a.name.cmp(&b.name));
    kept
}

impl<'a> Builder<'a> {
    pub(super) fn new(schema: &'a Schema) -> Self {
        Self {
            schema,
            structs: Vec::new(),
            index: HashMap::new(),
            related: HashSet::new(),
            unreviewed: Vec::new(),
            relations: false,
            pair: None,
        }
    }

    pub(super) fn decl(&self, name: &str) -> Option<Decl<'a>> {
        let schema = self.schema;
        if let Some(m) = schema.models.iter().find(|m| m.name == name) {
            return Some(Decl {
                model: true,
                fields: &m.fields,
                attributes: &m.attributes,
            });
        }
        if let Some(t) = schema.types.iter().find(|t| t.name == name) {
            return Some(Decl {
                model: false,
                fields: &t.fields,
                attributes: &[],
            });
        }
        let v = schema.views.iter().find(|v| v.name == name)?;
        Some(Decl {
            model: false,
            fields: &v.fields,
            attributes: &v.attributes,
        })
    }

    pub(super) fn is_model(&self, name: &str) -> bool {
        self.schema.models.iter().any(|m| m.name == name)
    }

    /// The fields of a model that are no relation.
    pub(super) fn own(&self, decl: Decl<'a>) -> Vec<&'a Field> {
        wire_fields(decl.fields)
            .into_iter()
            .filter(|f| !self.is_model(&f.ty.name))
            .collect()
    }

    /// Attributes that are on no list make the shape say so.
    pub(super) fn check(&mut self, attributes: &[Attribute]) {
        self.unreviewed.extend(attrs::unreviewed(attributes));
    }

    pub(super) fn anonymous(&mut self, fields: Vec<(&str, Node)>) -> usize {
        let fields = fields.into_iter().map(|(n, t)| (n.to_owned(), t)).collect();
        self.structs.push(Struct {
            fields,
            relations: Vec::new(),
        });
        self.structs.len() - 1
    }

    /// A declared type or model is one struct, however often it is used.
    pub(super) fn struct_(&mut self, name: &str) -> Result<Node, WireShapeError> {
        if let Some(i) = self.index.get(name) {
            return Ok(Node::Struct(*i));
        }
        let decl = self.decl(name).ok_or_else(|| unknown(name))?;
        let i = self.structs.len();
        // Reserved first, so that a type may refer to itself.
        self.index.insert(name.to_owned(), i);
        self.structs.push(Struct::default());
        self.check(decl.attributes);
        let own: Vec<&Field> = if decl.model {
            self.own(decl)
        } else {
            wire_fields(decl.fields)
        };
        for f in &own {
            self.check(&f.attributes);
        }
        let mut fields = Vec::with_capacity(own.len());
        for f in own {
            fields.push((f.name.clone(), self.field(f, decl, |n| n)?));
        }
        self.structs[i].fields = fields;
        Ok(Node::Struct(i))
    }

    pub(super) fn field(
        &mut self,
        f: &'a Field,
        decl: Decl<'a>,
        wrap: fn(Node) -> Node,
    ) -> Result<Node, WireShapeError> {
        let node = wrap(self.ref_(&f.ty, false)?);
        Ok(kept(f, decl, node))
    }
}

/// `@no_share` on a field, or `@@no_share` on its model, wherever the model
/// stands: the whole node is `apart`.
pub(super) fn kept(f: &Field, decl: Decl<'_>, node: Node) -> Node {
    if attrs::has(&f.attributes, "@no_share") || attrs::has(decl.attributes, "@@no_share") {
        node.apart()
    } else {
        node
    }
}
