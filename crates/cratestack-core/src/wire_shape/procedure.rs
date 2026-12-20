//! The roots of a procedure: its arguments in the order they were declared, and
//! its return type.

use super::WireShapeError;
use super::attrs;
use super::build::Builder;
use super::node::Node;
use super::roots::Roots;
use crate::schema::{Procedure, TypeArity};

impl<'a> Builder<'a> {
    pub(super) fn procedure(
        &mut self,
        p: &'a Procedure,
        subscription: bool,
    ) -> Result<Roots, WireShapeError> {
        self.check(&p.attributes);
        let mut kind = if subscription {
            "subscription"
        } else if p.return_type.arity == TypeArity::List {
            "sequence"
        } else {
            "unary"
        }
        .to_owned();
        if attrs::frames_unsigned(&p.attributes) {
            kind.push_str("-unsigned");
        }
        let mut args = Vec::with_capacity(p.args.len());
        for a in &p.args {
            args.push((a.name.as_str(), self.ref_(&a.ty, false)?));
        }
        let request = Node::Struct(self.anonymous(args));
        let stream = attrs::has(&p.attributes, "@stream");
        let streamed = stream || kind.starts_with("subscription");
        let mut response = self.ref_(&p.return_type, streamed)?;
        if attrs::has(&p.attributes, "@no_share") {
            response = response.apart();
        }
        if stream {
            kind = "stream".to_owned();
        }
        Ok(Roots {
            kind,
            request: Some(request),
            response,
            selectable: false,
        })
    }
}
