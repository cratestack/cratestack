//! [`CompactLayer`]: the tower layer and its configuration.

use std::sync::Arc;

use cratestack_codec_cbor::packed::{Limits, Served, Shape};
use cratestack_core::CratestackError;
use cratestack_core::compact::KeyTables;
use tower::Layer;

use super::packed::{Packed, REQUEST_VALUES};
use super::service::CompactService;

/// The compact-keys layer; see the [module docs](super).
#[derive(Clone)]
pub struct CompactLayer {
    pub(super) tables: Arc<KeyTables>,
    pub(super) body_limit: usize,
    /// Whether a table of an older contract marks texts
    /// ([`KeyNode::Text`](cratestack_core::compact::KeyNode::Text)).
    pub(super) texts: bool,
    /// The wire shapes served packed; `None` refuses a packed body.
    pub(super) packed: Option<Arc<Packed>>,
}

impl CompactLayer {
    /// A layer over `tables`. `body_limit_bytes` bounds a compact request
    /// body and the named body it expands to (pass the router's own limit).
    pub fn new(tables: KeyTables, body_limit_bytes: usize) -> Self {
        Self {
            texts: tables.has_texts(),
            tables: Arc::new(tables),
            body_limit: body_limit_bytes,
            packed: None,
        }
    }

    /// Serve packed bodies by `shapes`: canonical shape texts, one a line, such
    /// as the generated `PACKED_SHAPES` constant. A `@stream` or subscription
    /// shape is left out: it has no packed body of its own.
    pub fn with_packed(mut self, shapes: &str) -> Result<Self, CratestackError> {
        let invalid = |error| CratestackError::Internal(format!("wire shapes: {error}"));
        let shapes: Vec<Shape> = shapes
            .lines()
            .map(Shape::from_canonical)
            .collect::<Result<_, _>>()
            .map_err(invalid)?;
        let served = Served::new(shapes.into_iter().filter(|shape| !shape.is_streamed()));
        self.packed = Some(Arc::new(Packed {
            served: served.map_err(invalid)?,
            limits: Limits::default().with_request_values(REQUEST_VALUES),
        }));
        Ok(self)
    }

    /// How many values one packed request may stand for (65,536 unless set).
    /// Changes nothing without [`with_packed`](Self::with_packed).
    #[must_use]
    pub fn with_packed_request_values(mut self, values: u64) -> Self {
        if let Some(packed) = &self.packed {
            self.packed = Some(Arc::new(Packed {
                served: packed.served.clone(),
                limits: packed.limits.with_request_values(values),
            }));
        }
        self
    }

    /// [`new`](Self::new) over a [`KeyTables::to_bytes`] artifact, such as
    /// the generated `KEY_TABLES` constant.
    pub fn from_artifact(
        artifact: &[u8],
        body_limit_bytes: usize,
    ) -> Result<Self, CratestackError> {
        let tables = KeyTables::from_bytes(artifact)
            .map_err(|error| CratestackError::Internal(format!("key tables: {error}")))?;
        Ok(Self::new(tables, body_limit_bytes))
    }
}

impl<S> Layer<S> for CompactLayer {
    type Service = CompactService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        CompactService {
            inner,
            layer: self.clone(),
        }
    }
}
