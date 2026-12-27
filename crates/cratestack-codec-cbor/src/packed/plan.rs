//! The selection of a cut-down answer, learnt from its rows.

use cratestack_codec_packed::{Node, Selection, Shape, StructDef, Value};
use cratestack_core::CratestackError;

use super::fail;

/// What the rows of one model held so far. Every row must hold the same.
#[derive(Default)]
pub(super) enum Plan<'s> {
    /// This value cannot be cut down.
    #[default]
    None,
    Model(Box<Held<'s>>),
}

pub(super) struct Held<'s> {
    def: &'s StructDef,
    /// Which fields and relations the rows hold; `None` before the first row.
    held: Option<(Vec<bool>, Vec<bool>)>,
    relations: Vec<Plan<'s>>,
}

impl<'s> Plan<'s> {
    pub(super) fn for_shape(shape: &'s Shape) -> Self {
        let root = shape.selection_root().filter(|_| shape.selectable());
        root.map_or(Plan::None, |i| Self::model(shape, i))
    }

    fn model(shape: &'s Shape, index: usize) -> Self {
        shape.structs().get(index).map_or(Plan::None, |def| {
            Plan::Model(Box::new(Held {
                def,
                held: None,
                relations: Vec::new(),
            }))
        })
    }

    /// The plan of the relation `at`, made when a row first holds it: a model
    /// may relate to itself, so it is never made ahead.
    pub(super) fn relation(
        &mut self,
        shape: &'s Shape,
        def: &'s StructDef,
        at: usize,
    ) -> &mut Plan<'s> {
        let Plan::Model(held) = self else {
            return self;
        };
        held.relations
            .resize_with(def.relations.len(), Plan::default);
        let slot = &mut held.relations[at];
        if let (Plan::None, Some(target)) = (&*slot, target(&def.relations[at].1)) {
            *slot = Self::model(shape, target);
        }
        slot
    }

    pub(super) fn row(&mut self, fields: &[bool], related: &[bool]) -> Result<(), CratestackError> {
        let Plan::Model(model) = self else {
            return Err(fail("a row that cannot be cut down"));
        };
        match &model.held {
            None => model.held = Some((fields.to_vec(), related.to_vec())),
            Some((f, r)) if f == fields && r == related => {}
            Some(_) => return Err(fail("the rows of one answer hold different fields")),
        }
        Ok(())
    }

    /// The value with its selection, `None` for whole rows.
    pub(super) fn settle(
        self,
        value: Value,
    ) -> Result<(Value, Option<Selection>), CratestackError> {
        let Plan::Model(held) = self else {
            return Ok((value, None));
        };
        let Some((fields, related)) = &held.held else {
            return Ok((value, None));
        };
        if fields.iter().all(|f| *f) && related.iter().all(|r| !*r) {
            return Ok((value, None));
        }
        Ok((value, Some(held.selection())))
    }
}

impl Held<'_> {
    fn selection(self) -> Selection {
        // Related rows that nobody holds (all null or empty): whole ones, which
        // write no more than any other choice.
        let (fields, related) = self.held.unwrap_or_else(|| {
            (
                vec![true; self.def.fields.len()],
                vec![false; self.def.relations.len()],
            )
        });
        let mut plans = self.relations;
        plans.resize_with(related.len(), Plan::default);
        let include = related
            .into_iter()
            .zip(plans)
            .map(|(held, plan)| match plan {
                Plan::Model(inner) if held => Some(inner.selection()),
                _ => None,
            })
            .collect();
        Selection { fields, include }
    }
}

fn target(node: &Node) -> Option<usize> {
    match node {
        Node::One(i) | Node::Many(i) => Some(*i),
        Node::Apart(inner) => target(inner),
        _ => None,
    }
}
