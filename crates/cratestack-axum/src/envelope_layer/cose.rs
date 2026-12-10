//! The COSE envelope's server side (feature `cose`): the `ServerEnvelope`
//! impl for `CoseEnvelope` and the Sign1 + Mac0 composite.

mod composite;
mod inner;

pub use composite::CompositeEnvelope;
