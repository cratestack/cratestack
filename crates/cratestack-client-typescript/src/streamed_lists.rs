//! Streamed lists on a REST package (cratestack#997): a list-returning
//! procedure the server can answer as `application/cbor-seq` gets a
//! `<name>Stream` sibling, which needs the runtime's `stream()` and the four
//! files it reads through (`stream.ts` and the scanner it reuses, the one an
//! RPC package's `@stream` reader is built on). A schema with no such
//! procedure renders none of it, byte for byte as before.

use cratestack_core::{Schema, TransportStyle, TypeArity, TypeRef};

use crate::templates::{OutputPath, TemplateSpec};

/// `T[]`, not `Page<T>`: the only return shape the server streams.
pub(crate) fn is_streamable(return_type: &TypeRef) -> bool {
    matches!(return_type.arity, TypeArity::List)
        && !return_type.is_page()
        && !return_type.is_find_many()
}

/// A REST schema with at least one streamable query or mutation procedure.
pub(crate) fn has_streamed_lists(schema: &Schema) -> bool {
    schema.transport == TransportStyle::Rest
        && schema
            .procedures
            .iter()
            .any(|procedure| is_streamable(&procedure.return_type))
}

/// The default layout's files; the `--swr` layout's copies are below.
pub(crate) const STREAM_TEMPLATE_SPECS: &[TemplateSpec] = &[
    TemplateSpec {
        template_name: "rpc-cbor-argument.ts.j2",
        output_path: OutputPath::Fixed("src/cbor-argument.ts"),
        default_source: include_str!("../templates/src/rpc-cbor-argument.ts.j2"),
    },
    TemplateSpec {
        template_name: "rpc-cbor-item.ts.j2",
        output_path: OutputPath::Fixed("src/cbor-item.ts"),
        default_source: include_str!("../templates/src/rpc-cbor-item.ts.j2"),
    },
    TemplateSpec {
        template_name: "rpc-cbor-seq.ts.j2",
        output_path: OutputPath::Fixed("src/cbor-seq.ts"),
        default_source: include_str!("../templates/src/rpc-cbor-seq.ts.j2"),
    },
    TemplateSpec {
        template_name: "rest-stream.ts.j2",
        output_path: OutputPath::Fixed("src/stream.ts"),
        default_source: include_str!("../templates/src/rest-stream.ts.j2"),
    },
];

pub(crate) const SWR_STREAM_TEMPLATE_SPECS: &[TemplateSpec] = &[
    TemplateSpec {
        template_name: "rpc-cbor-argument.ts.j2",
        output_path: OutputPath::Fixed("src/swr/cbor-argument.ts"),
        default_source: include_str!("../templates/src/rpc-cbor-argument.ts.j2"),
    },
    TemplateSpec {
        template_name: "rpc-cbor-item.ts.j2",
        output_path: OutputPath::Fixed("src/swr/cbor-item.ts"),
        default_source: include_str!("../templates/src/rpc-cbor-item.ts.j2"),
    },
    TemplateSpec {
        template_name: "rpc-cbor-seq.ts.j2",
        output_path: OutputPath::Fixed("src/swr/cbor-seq.ts"),
        default_source: include_str!("../templates/src/rpc-cbor-seq.ts.j2"),
    },
    TemplateSpec {
        template_name: "rest-stream.ts.j2",
        output_path: OutputPath::Fixed("src/swr/stream.ts"),
        default_source: include_str!("../templates/src/rest-stream.ts.j2"),
    },
];
