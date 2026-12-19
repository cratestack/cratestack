//! Section 7: the selection that a cut-down answer starts with.

use super::cursor::Reader;
use crate::error::Refused;
use crate::members::relation_target;
use crate::value::Selection;

impl Reader<'_, '_> {
    /// The first bit of an answer that can be cut down: 0 is whole rows, 1
    /// is a selection of the model, which follows.
    pub(crate) fn mark(&mut self) -> Result<Option<Selection>, Refused> {
        if !self.shape.selectable() || !self.bit()? {
            return Ok(None);
        }
        let Some(row) = self.shape.selection_root() else {
            return Err(Refused::invalid("this answer cannot be cut down"));
        };
        let sel = self.selection(row, 1)?;
        if sel.include.iter().all(Option::is_none) && sel.fields.iter().all(|f| *f) {
            return Err(Refused::invalid(
                "a selection of everything is written as whole rows",
            ));
        }
        Ok(Some(sel))
    }

    /// One bit for each field, then for each relation one bit, and when it is
    /// 1 the whole selection of that related model at once.
    fn selection(&mut self, row: usize, level: u32) -> Result<Selection, Refused> {
        if level > self.limits.depth {
            return Err(Refused::invalid("a selection nests deeper than the limit"));
        }
        let Some(def) = self.shape.def(row) else {
            return Err(Refused::invalid(
                "a selection of a struct that is not there",
            ));
        };
        // Each field and each relation of the model is a value of the message,
        // paid for before its bit is read: a selection is part of the body.
        self.budget
            .spend((def.fields.len() + def.relations.len()) as u64)?;
        let fields = (0..def.fields.len())
            .map(|_| self.bit())
            .collect::<Result<Vec<_>, _>>()?;
        let mut include = Vec::with_capacity(def.relations.len());
        for (_, node) in &def.relations {
            let inner = match (self.bit()?, relation_target(node)) {
                (true, Some(target)) => Some(self.selection(target, level + 1)?),
                _ => None,
            };
            include.push(inner);
        }
        Ok(Selection { fields, include })
    }
}
