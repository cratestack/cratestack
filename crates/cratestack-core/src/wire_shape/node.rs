//! The nodes of a wire shape and its canonical text: one JSON object in UTF-8,
//! without spaces, with its keys in the order of their bytes.

/// A node of a shape. `Struct`, `Model`, `One` and `Many` hold the number of
/// a struct of the shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Node {
    Scalar(&'static str),
    Int(u32),
    Vector(u32),
    EnumNames(Vec<String>),
    EnumNumbered(Vec<(i64, String)>),
    EnumOpen,
    Opt(Box<Node>),
    List(Box<Node>),
    Patch(Box<Node>),
    Apart(Box<Node>),
    Struct(usize),
    Model(usize),
    One(usize),
    Many(usize),
}

impl Node {
    pub(super) fn opt(self) -> Node {
        Node::Opt(Box::new(self))
    }

    pub(super) fn list(self) -> Node {
        Node::List(Box::new(self))
    }

    pub(super) fn patch(self) -> Node {
        Node::Patch(Box::new(self))
    }

    pub(super) fn apart(self) -> Node {
        Node::Apart(Box::new(self))
    }

    /// The same node with each struct number sent through `map`.
    pub(super) fn moved(&self, map: &dyn Fn(usize) -> usize) -> Node {
        match self {
            Node::Opt(n) => Node::Opt(Box::new(n.moved(map))),
            Node::List(n) => Node::List(Box::new(n.moved(map))),
            Node::Patch(n) => Node::Patch(Box::new(n.moved(map))),
            Node::Apart(n) => Node::Apart(Box::new(n.moved(map))),
            Node::Struct(i) => Node::Struct(map(*i)),
            Node::Model(i) => Node::Model(map(*i)),
            Node::One(i) => Node::One(map(*i)),
            Node::Many(i) => Node::Many(map(*i)),
            other => other.clone(),
        }
    }
}

/// One struct: its fields, then its relations, each `(name, node)`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Struct {
    pub(super) fields: Vec<(String, Node)>,
    pub(super) relations: Vec<(String, Node)>,
}

/// Everything the canonical text holds.
pub(super) struct Parts {
    pub(super) key: String,
    pub(super) kind: String,
    pub(super) request: Option<Node>,
    pub(super) response: Node,
    pub(super) selectable: bool,
    pub(super) structs: Vec<Struct>,
    pub(super) unreviewed: Vec<String>,
}

pub(super) fn canonical(p: &Parts) -> String {
    let mut out = String::from("{\"key\":");
    text(&mut out, &p.key);
    out.push_str(",\"kind\":");
    text(&mut out, &p.kind);
    out.push_str(",\"request\":");
    match &p.request {
        Some(n) => node(&mut out, n),
        None => out.push_str("null"),
    }
    out.push_str(",\"response\":");
    node(&mut out, &p.response);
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

fn wrapped(out: &mut String, head: &str, inner: &Node) {
    out.push_str("[\"");
    out.push_str(head);
    out.push_str("\",");
    node(out, inner);
    out.push(']');
}

fn node(out: &mut String, n: &Node) {
    match n {
        Node::Scalar(name) => text(out, name),
        Node::Int(bits) => out.push_str(&format!("[\"Int\",{bits}]")),
        Node::Vector(size) => out.push_str(&format!("[\"Vector\",{size}]")),
        Node::EnumOpen => out.push_str("[\"enum\",\"open\"]"),
        Node::EnumNames(names) => {
            out.push_str("[\"enum\",[");
            for (i, name) in names.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                text(out, name);
            }
            out.push_str("]]");
        }
        Node::EnumNumbered(items) => {
            out.push_str("[\"enum\",[");
            for (i, (number, name)) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&format!("[{number},"));
                text(out, name);
                out.push(']');
            }
            out.push_str("]]");
        }
        Node::Opt(i) => wrapped(out, "opt", i),
        Node::List(i) => wrapped(out, "list", i),
        Node::Patch(i) => wrapped(out, "patch", i),
        Node::Apart(i) => wrapped(out, "apart", i),
        Node::Struct(i) => out.push_str(&format!("[\"struct\",{i}]")),
        Node::Model(i) => out.push_str(&format!("[\"model\",{i}]")),
        Node::One(i) => out.push_str(&format!("[\"one\",{i}]")),
        Node::Many(i) => out.push_str(&format!("[\"many\",{i}]")),
    }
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
