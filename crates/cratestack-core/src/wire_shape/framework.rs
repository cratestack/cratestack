//! The structs that CrateStack owns, and the answer of a model with its
//! relations: `Page`, the filters of a `FindMany`, and a row that can be cut
//! down.

use super::attrs;
use super::build::{Builder, kept, wire_fields};
use super::node::Node;
use super::{WireShapeError, unknown};
use crate::schema::{Field, TypeArity};

/// The types a `where` of a `FindMany` has a filter for, besides enums.
const FILTERED: &[&str] = &[
    "String", "Cuid", "Int", "BigInt", "Float", "Boolean", "Uuid", "DateTime", "Decimal",
];

impl<'a> Builder<'a> {
    pub(super) fn page(&mut self, cursor: bool, item: Node) -> Node {
        if cursor {
            let fields = vec![
                ("items", item.list()),
                ("nextCursor", Node::Scalar("String").opt()),
            ];
            return Node::Struct(self.anonymous(fields));
        }
        let info = vec![
            ("hasNextPage", Node::Scalar("Boolean")),
            ("hasPreviousPage", Node::Scalar("Boolean")),
            ("limit", Node::Scalar("Int").opt()),
            ("nextCursor", Node::Scalar("String").opt()),
            ("offset", Node::Scalar("Int").opt()),
        ];
        let info = self.anonymous(info);
        let fields = vec![
            ("items", item.list()),
            ("pageInfo", Node::Struct(info)),
            ("totalCount", Node::Scalar("Int").opt()),
        ];
        Node::Struct(self.anonymous(fields))
    }

    pub(super) fn find_many(&mut self, model: &str) -> Result<Node, WireShapeError> {
        let decl = self.decl(model).ok_or_else(|| unknown(model))?;
        let fields: Vec<&'a Field> = self
            .own(decl)
            .into_iter()
            .filter(|f| !attrs::has(&f.attributes, "@computed"))
            .collect();
        self.check(decl.attributes);
        for f in &fields {
            self.check(&f.attributes);
        }
        let mut names: Vec<String> = fields.iter().map(|f| f.name.clone()).collect();
        names.sort();
        let order = vec![
            (
                "direction",
                Node::EnumNames(vec!["Asc".into(), "Desc".into()]),
            ),
            ("field", Node::EnumNames(names)),
        ];
        let order = Node::Struct(self.anonymous(order));
        let mut wheres: Vec<(String, Node)> = Vec::new();
        for f in &fields {
            let filtered = FILTERED.contains(&f.ty.name.as_str())
                || self.schema.enums.iter().any(|e| e.name == f.ty.name);
            if f.ty.arity == TypeArity::List || !filtered {
                continue;
            }
            let v = self.base(&f.ty)?;
            let o = v.clone().opt();
            let filter = vec![
                ("contains", Node::Scalar("String").opt()),
                ("eq", o.clone()),
                ("gt", o.clone()),
                ("gte", o.clone()),
                ("in", v.list().opt()),
                ("isNull", Node::Scalar("Boolean").opt()),
                ("lt", o.clone()),
                ("lte", o.clone()),
                ("ne", o),
                ("startsWith", Node::Scalar("String").opt()),
            ];
            wheres.push((f.name.clone(), Node::Struct(self.anonymous(filter)).opt()));
        }
        let wheres: Vec<(&str, Node)> = wheres
            .iter()
            .map(|(n, t)| (n.as_str(), t.clone()))
            .collect();
        let wheres = Node::Struct(self.anonymous(wheres));
        let fields = vec![("orderBy", order.list().opt()), ("where", wheres.opt())];
        Ok(Node::Struct(self.anonymous(fields)))
    }

    /// A model as an answer carries it: its own fields, and its relations
    /// for `include`.
    pub(super) fn model_struct(&mut self, name: &str) -> Result<Node, WireShapeError> {
        let Node::Struct(i) = self.struct_(name)? else {
            return Err(unknown(name));
        };
        if self.related.contains(name) {
            return Ok(Node::Model(i));
        }
        self.related.insert(name.to_owned());
        let decl = self.decl(name).ok_or_else(|| unknown(name))?;
        for f in wire_fields(decl.fields) {
            if !self.is_model(&f.ty.name) {
                continue;
            }
            if self.relations {
                self.check(&f.attributes);
            }
            let Node::Model(target) = self.model_struct(&f.ty.name)? else {
                return Err(unknown(&f.ty.name));
            };
            let node = if f.ty.arity == TypeArity::List {
                Node::Many(target)
            } else {
                Node::One(target)
            };
            self.structs[i]
                .relations
                .push((f.name.clone(), kept(f, decl, node)));
        }
        Ok(Node::Model(i))
    }
}
