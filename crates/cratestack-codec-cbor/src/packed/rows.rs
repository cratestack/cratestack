//! One struct or model row of a named body, and the pairs of `include_fields`.

use cratestack_codec_packed::{Node, Value};
use cratestack_core::CratestackError;
use minicbor::Decoder;

use super::fail;
use super::from_named::{Reader, at_break};
use super::plan::Plan;

impl<'s> Reader<'s> {
    /// The fields in the order of the shape, then the relations a selection
    /// included. A key the shape does not know is dropped: the peer's shape
    /// is older than the field.
    pub(super) fn row(
        &mut self,
        d: &mut Decoder<'_>,
        node: &'s Node,
        plan: &mut Plan<'s>,
        level: u32,
    ) -> Result<Value, CratestackError> {
        let (index, model) = match node {
            Node::Struct(i) => (*i, false),
            Node::Model(i) | Node::One(i) | Node::Many(i) => (*i, true),
            _ => return Err(fail("a struct is expected")),
        };
        let shape = self.shape;
        let def = shape
            .structs()
            .get(index)
            .ok_or_else(|| fail("a struct that is not there"))?;
        let cut = model && shape.selectable();
        let mut fields: Vec<Option<Value>> = vec![None; def.fields.len()];
        let mut related: Vec<Option<Value>> = vec![None; def.relations.len()];
        self.spend((fields.len() + related.len()) as u64)?;
        let len = d.map().map_err(fail)?;
        let (mut seen, mut next) = (0, 0);
        while len.is_none_or(|n| seen < n) {
            if len.is_none() && at_break(d)? {
                break;
            }
            seen += 1;
            let key = d.str().map_err(fail)?;
            // Serde writes the fields in their declared order, so the place after
            // the last one is a good first guess and a search is the fallback.
            let at = match def.fields.get(next) {
                Some((name, _)) if name == key => Some(next),
                _ => def.fields.iter().position(|(name, _)| name == key),
            };
            let named = |e: CratestackError| {
                fail(format!("`{key}`: {}", e.detail().unwrap_or("not readable")))
            };
            if let Some(at) = at {
                next = at + 1;
                // A `Page` or a `ModelEvent` holds the rows a selection cut down.
                let mut whole = Plan::None;
                let inner = if model { &mut whole } else { &mut *plan };
                let value = self.value(d, &def.fields[at].1, inner, level + 1);
                fields[at] = Some(value.map_err(named)?);
            } else if let Some(at) = def
                .relations
                .iter()
                .position(|(name, _)| cut && name == key)
            {
                let inner = plan.relation(shape, def, at);
                let value = self.value(d, &def.relations[at].1, inner, level + 1);
                related[at] = Some(value.map_err(named)?);
            } else {
                d.skip().map_err(fail)?;
            }
        }
        if cut {
            let held = |v: &[Option<Value>]| v.iter().map(Option::is_some).collect::<Vec<_>>();
            plan.row(&held(&fields), &held(&related))?;
            return Ok(Value::Struct(
                fields.into_iter().chain(related).flatten().collect(),
            ));
        }
        let whole = def.fields.iter().zip(fields);
        whole
            .map(|((name, node), value)| match value {
                Some(value) => Ok(value),
                None => absent(node).ok_or_else(|| fail(format!("`{name}` is missing"))),
            })
            .collect::<Result<_, _>>()
            .map(Value::Struct)
    }
}

/// What a key that is not there stands for, as the generated `Deserialize`
/// reads it; `None` when the field is required.
fn absent(node: &Node) -> Option<Value> {
    match node {
        Node::Apart(inner) => absent(inner),
        Node::Opt(_) | Node::One(_) => Some(Value::Null),
        Node::Patch(_) => Some(Value::Untouched),
        Node::List(_) | Node::Many(_) => Some(Value::List(Vec::new())),
        _ => None,
    }
}

/// `{"author": ["id", "name"]}` as pairs in ascending order of the relation.
/// `relation` is the place of the name in the pair's struct.
pub(super) fn pairs(d: &mut Decoder<'_>, relation: usize) -> Result<Value, CratestackError> {
    let len = d.map().map_err(fail)?;
    let mut found: Vec<(String, Value)> = Vec::new();
    while len.is_none_or(|n| (found.len() as u64) < n) {
        if len.is_none() && at_break(d)? {
            break;
        }
        let name = d.str().map_err(fail)?.to_owned();
        let mut fields = Vec::new();
        for field in d.array_iter::<&str>().map_err(fail)? {
            fields.push(Value::Text(field.map_err(fail)?.to_owned()));
        }
        found.push((name, Value::List(fields)));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let pair = |(name, fields)| {
        let mut pair = vec![fields];
        pair.insert(relation.min(1), Value::Text(name));
        Value::Struct(pair)
    };
    Ok(Value::List(found.into_iter().map(pair).collect()))
}
