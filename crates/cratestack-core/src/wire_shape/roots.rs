//! The two roots of a shape, the request and the response, for each kind of
//! operation.

use super::attrs;
use super::build::Builder;
use super::node::Node;
use super::{WireShapeError, unknown};
use crate::op_list::ModelVerb;
use crate::schema::{Field, Model};

pub(super) struct Roots {
    pub(super) kind: String,
    pub(super) request: Option<Node>,
    pub(super) response: Node,
    pub(super) selectable: bool,
}

fn string() -> Node {
    Node::Scalar("String")
}

fn texts() -> Node {
    string().list().opt()
}

impl<'a> Builder<'a> {
    fn id_node(&mut self, stored: &[&'a Field], model: &str) -> Result<Node, WireShapeError> {
        let id = stored.iter().find(|f| attrs::has(&f.attributes, "@id"));
        match id {
            Some(f) => self.base(&f.ty),
            None => Err(WireShapeError::NoSingleId {
                model: model.to_owned(),
            }),
        }
    }

    pub(super) fn model(
        &mut self,
        m: &'a Model,
        verb: ModelVerb,
        rpc: bool,
    ) -> Result<Roots, WireShapeError> {
        let decl = self.decl(&m.name).ok_or_else(|| unknown(&m.name))?;
        let stored: Vec<&'a Field> = self
            .own(decl)
            .into_iter()
            .filter(|f| !attrs::has(&f.attributes, "@computed"))
            .collect();
        // Every operation of a model has the key of the model in its shape, or can: with a
        // composite key none of its operations is covered, and REST says so as well.
        self.id_node(&stored, &m.name)?;
        let without = |names: &[&str]| -> Vec<&'a Field> {
            stored
                .iter()
                .copied()
                .filter(|f| !attrs::has_any(&f.attributes, names))
                .collect()
        };
        let selection = |s: &mut Self| -> Vec<(&'static str, Node)> {
            let _ = s;
            vec![
                ("computedParams", string().opt()),
                ("fields", texts()),
                ("include", texts()),
            ]
        };
        self.relations = matches!(
            verb,
            ModelVerb::Get | ModelVerb::List | ModelVerb::Subscribe
        );
        let request = match verb {
            ModelVerb::Create => {
                let skip = [
                    "@default",
                    "@identity",
                    "@generated",
                    "@readonly",
                    "@version",
                ];
                let mut fields = Vec::new();
                for f in without(&skip) {
                    fields.push((f.name.as_str(), self.field(f, decl, |n| n)?));
                }
                Some(Node::Struct(self.anonymous(fields)))
            }
            ModelVerb::Update => {
                let skip = ["@id", "@identity", "@generated", "@readonly", "@version"];
                let mut fields = Vec::new();
                for f in without(&skip) {
                    fields.push((f.name.as_str(), self.field(f, decl, Node::patch)?));
                }
                let patch = Node::Struct(self.anonymous(fields));
                if rpc {
                    let id = self.id_node(&stored, &m.name)?;
                    Some(Node::Struct(
                        self.anonymous(vec![("id", id), ("patch", patch)]),
                    ))
                } else {
                    Some(patch)
                }
            }
            ModelVerb::Get | ModelVerb::Delete if rpc => {
                let mut fields = vec![("id", self.id_node(&stored, &m.name)?)];
                if verb == ModelVerb::Get {
                    let pair = self.pairs();
                    fields.extend(selection(self));
                    fields.push(("include_fields", Node::Struct(pair).list()));
                }
                fields.sort_by(|a, b| a.0.cmp(b.0));
                Some(Node::Struct(self.anonymous(fields)))
            }
            ModelVerb::List if rpc => {
                let pair = self.pairs();
                let predicate = self.predicate();
                let mut fields = selection(self);
                fields.extend([
                    ("include_fields", Node::Struct(pair).list()),
                    ("cursor", string().opt()),
                    ("filters", Node::Struct(predicate).list()),
                    ("limit", Node::Scalar("Int").opt()),
                    ("offset", Node::Scalar("Int").opt()),
                    ("or", string().opt()),
                    ("sort", string().opt()),
                    ("where", string().opt()),
                ]);
                fields.sort_by(|a, b| a.0.cmp(b.0));
                Some(Node::Struct(self.anonymous(fields)))
            }
            ModelVerb::Subscribe => {
                let predicate = self.predicate();
                let fields = vec![
                    ("fields", texts()),
                    ("filters", Node::Struct(predicate).list()),
                    ("operations", texts()),
                    ("or", string().opt()),
                    ("where", string().opt()),
                ];
                Some(Node::Struct(self.anonymous(fields)))
            }
            _ => None,
        };
        let selectable = self.relations;
        let row = if selectable {
            self.model_struct(&m.name)?
        } else {
            let Node::Struct(i) = self.struct_(&m.name)? else {
                return Err(unknown(&m.name));
            };
            Node::Model(i)
        };
        let response = match verb {
            ModelVerb::List if attrs::has(&m.attributes, "@@paged") => self.page(false, row),
            ModelVerb::List => row.list(),
            ModelVerb::Subscribe => {
                let fields = vec![
                    ("data", row),
                    ("event_id", Node::Scalar("Uuid")),
                    ("matches", Node::Scalar("Boolean")),
                    ("occurred_at", Node::Scalar("DateTime")),
                    (
                        "operation",
                        Node::EnumNames(vec!["Created".into(), "Deleted".into(), "Updated".into()]),
                    ),
                ];
                Node::Struct(self.anonymous(fields))
            }
            _ => row,
        };
        let kind = if verb == ModelVerb::Subscribe {
            "subscription"
        } else {
            "unary"
        };
        Ok(Roots {
            kind: kind.to_owned(),
            request,
            response,
            selectable,
        })
    }

    /// The pairs of `include_fields`: the fields of one relation.
    fn pairs(&mut self) -> usize {
        let pair = self.anonymous(vec![("fields", string().list()), ("relation", string())]);
        self.pair = Some(pair);
        pair
    }

    /// A filter of the query string: its key and its value.
    fn predicate(&mut self) -> usize {
        self.anonymous(vec![("key", string()), ("value", string())])
    }
}
