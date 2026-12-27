//! The positional [`Value`] of a shape to named CBOR.

use cratestack_codec_packed::{Labels, Node, Scalar, Selection, Shape, StructDef, Value};
use cratestack_core::CratestackError;
use minicbor::Encoder;

use super::{fail, text};

type Out<'o> = Encoder<&'o mut Vec<u8>>;

pub(super) fn write(
    shape: &Shape,
    node: &Node,
    selection: Option<&Selection>,
    value: &Value,
) -> Result<Vec<u8>, CratestackError> {
    let mut out = Vec::new();
    put(shape, &mut Encoder::new(&mut out), node, selection, value)?;
    Ok(out)
}

/// The selection goes on through lists and plain structs (`Page`) to the
/// model rows it belongs to.
fn put(
    shape: &Shape,
    e: &mut Out<'_>,
    node: &Node,
    sel: Option<&Selection>,
    value: &Value,
) -> Result<(), CratestackError> {
    if matches!(value, Value::Null) {
        return e.null().map(drop).map_err(fail);
    }
    match (node, value) {
        (Node::Apart(inner) | Node::Opt(inner) | Node::Patch(inner), _) => {
            put(shape, e, inner, sel, value)
        }
        (Node::List(inner), Value::List(items)) => {
            if let (Node::Struct(i), Some((pair, relation))) = (&**inner, shape.pair())
                && *i == pair
            {
                return pairs(shape, e, inner, items, relation);
            }
            e.array(items.len() as u64).map_err(fail)?;
            items.iter().try_for_each(|v| put(shape, e, inner, sel, v))
        }
        (Node::Many(i), Value::List(items)) => {
            e.array(items.len() as u64).map_err(fail)?;
            let row = Node::Model(*i);
            items.iter().try_for_each(|v| put(shape, e, &row, sel, v))
        }
        (Node::Struct(i) | Node::Model(i) | Node::One(i), Value::Struct(values)) => {
            let def = shape
                .structs()
                .get(*i)
                .ok_or_else(|| fail("a struct that is not there"))?;
            match sel.filter(|_| !matches!(node, Node::Struct(_))) {
                None => members(shape, e, def.fields.iter().map(|m| (m, sel)), values),
                Some(sel) => members(shape, e, selected(def, sel), values),
            }
        }
        _ => scalar(e, node, value),
    }
}

/// The selected fields, then the included relations with their own selection.
fn selected<'a>(
    def: &'a StructDef,
    sel: &'a Selection,
) -> impl Iterator<Item = (&'a (String, Node), Option<&'a Selection>)> {
    let fields = def.fields.iter().zip(&sel.fields);
    let related = def.relations.iter().zip(&sel.include);
    fields
        .filter(|(_, chosen)| **chosen)
        .map(|(field, _)| (field, None))
        .chain(related.filter_map(|(r, inner)| Some((r, Some(inner.as_ref()?)))))
}

fn members<'a>(
    shape: &Shape,
    e: &mut Out<'_>,
    names: impl Iterator<Item = (&'a (String, Node), Option<&'a Selection>)>,
    values: &[Value],
) -> Result<(), CratestackError> {
    let touched = values.iter().filter(|v| !matches!(v, Value::Untouched));
    e.map(touched.count() as u64).map_err(fail)?;
    for (((name, node), sel), value) in names.zip(values) {
        if !matches!(value, Value::Untouched) {
            e.str(name).map_err(fail)?;
            put(shape, e, node, sel, value)?;
        }
    }
    Ok(())
}

/// `include_fields`: the pairs as the map the handlers read.
fn pairs(
    shape: &Shape,
    e: &mut Out<'_>,
    pair: &Node,
    items: &[Value],
    relation: usize,
) -> Result<(), CratestackError> {
    let (Node::Struct(i), other) = (pair, 1 - relation.min(1)) else {
        return Err(fail("a pair is a struct"));
    };
    let def = &shape.structs()[*i];
    e.map(items.len() as u64).map_err(fail)?;
    for item in items {
        let Value::Struct(values) = item else {
            return Err(fail("a pair is expected"));
        };
        put(shape, e, &def.fields[relation].1, None, &values[relation])?;
        put(shape, e, &def.fields[other].1, None, &values[other])?;
    }
    Ok(())
}

fn scalar(e: &mut Out<'_>, node: &Node, value: &Value) -> Result<(), CratestackError> {
    match (node, value) {
        (_, Value::Bool(b)) => e.bool(*b),
        (Node::Scalar(Scalar::BigInt), Value::Int(i)) => e.str(&i.to_string()),
        (_, Value::Int(i)) => e.i64(*i),
        (_, Value::Float(f)) => e.f64(*f),
        (_, Value::Decimal(d)) => e.str(&text::decimal_text(d)),
        (_, Value::DateTime { seconds, nanos }) => e.str(&text::date_time_text(*seconds, *nanos)?),
        (_, Value::Uuid(id)) => e.bytes(id),
        (_, Value::Text(t)) => e.str(t),
        (_, Value::Bytes(b)) => e.bytes(b),
        (_, Value::Vector(items)) => {
            e.array(items.len() as u64).map_err(fail)?;
            for item in items {
                e.f32(*item).map_err(fail)?;
            }
            return Ok(());
        }
        (_, Value::Json(b)) => {
            e.writer_mut().extend_from_slice(b);
            return Ok(());
        }
        (_, Value::Number(n)) => e.u16(*n),
        (Node::Enum(Labels::Names(names)), Value::Place(p)) => match names.get(usize::from(*p)) {
            Some(name) => e.str(name),
            None => return Err(fail("a place beyond the enum")),
        },
        (Node::Enum(Labels::Numbered(pairs)), Value::Place(p)) => {
            match pairs.get(usize::from(*p)) {
                Some((number, _)) => e.i64(*number),
                None => return Err(fail("a place beyond the enum")),
            }
        }
        _ => return Err(fail("a value that does not fit its shape")),
    }
    .map(drop)
    .map_err(fail)
}
