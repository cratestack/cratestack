//! Writes the canonical text: one JSON object in UTF-8, without spaces, with
//! its keys in the order of section 3 (which is also their byte order).

use super::{Kind, Labels, Node, Scalar, StructDef};

pub(super) struct Parts<'a> {
    pub key: &'a str,
    pub kind: Kind,
    pub request: Option<&'a Node>,
    pub response: &'a Node,
    pub selectable: bool,
    pub structs: &'a [StructDef],
    pub unreviewed: &'a [String],
}

pub(super) fn canonical(p: &Parts<'_>) -> String {
    let mut out = String::from("{\"key\":");
    text(&mut out, p.key);
    out.push_str(",\"kind\":");
    text(&mut out, p.kind.text());
    out.push_str(",\"request\":");
    match p.request {
        Some(n) => node(&mut out, n),
        None => out.push_str("null"),
    }
    out.push_str(",\"response\":");
    node(&mut out, p.response);
    out.push_str(",\"selectable\":");
    out.push_str(if p.selectable { "true" } else { "false" });
    out.push_str(",\"structs\":[");
    for (i, s) in p.structs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('[');
        named(&mut out, &s.fields);
        out.push(',');
        named(&mut out, &s.relations);
        out.push(']');
    }
    out.push(']');
    if !p.unreviewed.is_empty() {
        out.push_str(",\"unreviewed\":[");
        for (i, a) in p.unreviewed.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            text(&mut out, a);
        }
        out.push(']');
    }
    out.push('}');
    out
}

fn named(out: &mut String, items: &[(String, Node)]) {
    out.push('[');
    for (i, (name, n)) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('[');
        text(out, name);
        out.push(',');
        node(out, n);
        out.push(']');
    }
    out.push(']');
}

fn scalar_name(s: Scalar) -> &'static str {
    match s {
        Scalar::String => "String",
        Scalar::Cuid => "Cuid",
        Scalar::Int => "Int",
        Scalar::BigInt => "BigInt",
        Scalar::Float => "Float",
        Scalar::Boolean => "Boolean",
        Scalar::DateTime => "DateTime",
        Scalar::Decimal => "Decimal",
        Scalar::Json => "Json",
        Scalar::Bytes => "Bytes",
        Scalar::Uuid => "Uuid",
        Scalar::Geography => "Geography",
        Scalar::Geometry => "Geometry",
    }
}

fn node(out: &mut String, n: &Node) {
    let pair = |out: &mut String, head: &str, inner: &Node| {
        out.push_str("[\"");
        out.push_str(head);
        out.push_str("\",");
        node(out, inner);
        out.push(']');
    };
    let index = |out: &mut String, head: &str, i: usize| {
        out.push_str(&format!("[\"{head}\",{i}]"));
    };
    match n {
        Node::Scalar(s) => text(out, scalar_name(*s)),
        Node::Int(bits) => out.push_str(&format!("[\"Int\",{bits}]")),
        Node::Vector(size) => out.push_str(&format!("[\"Vector\",{size}]")),
        Node::Open(_) => out.push_str("[\"enum\",\"open\"]"),
        Node::Enum(labels) => labels_text(out, labels),
        Node::Opt(i) => pair(out, "opt", i),
        Node::List(i) => pair(out, "list", i),
        Node::Patch(i) => pair(out, "patch", i),
        Node::Apart(i) => pair(out, "apart", i),
        Node::Struct(i) => index(out, "struct", *i),
        Node::Model(i) => index(out, "model", *i),
        Node::One(i) => index(out, "one", *i),
        Node::Many(i) => index(out, "many", *i),
    }
}

fn labels_text(out: &mut String, labels: &Labels) {
    out.push_str("[\"enum\",[");
    match labels {
        Labels::Names(names) => {
            for (i, name) in names.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                text(out, name);
            }
        }
        Labels::Numbered(items) => {
            for (i, (number, name)) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&format!("[{number},"));
                text(out, name);
                out.push(']');
            }
        }
    }
    out.push_str("]]");
}

/// A JSON text. Only `"`, `\` and the characters below U+0020 are escaped, in
/// their shortest form; everything else, also non-ASCII, stays as it is.
fn text(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}
