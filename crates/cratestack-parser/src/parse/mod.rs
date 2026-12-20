mod arg_split;
mod attribute_run;
mod attribute_spacing;
mod blocks;
mod directives;
mod enum_body;
mod fields;
mod format_chars;
mod hidden_breaks;
pub(crate) mod mcp;
mod models;
mod parsed_file;
mod procedure_docs;
mod procedures;
mod queries;
mod single_source;
mod sql_attribute;
mod topics;
mod types;
mod views;

use std::collections::BTreeSet;

use cratestack_core::{
    AuthBlock, ConfigEntry, Datasource, EnumDecl, ExtensionKind, MixinDecl, Model, Query, Schema,
    TransportStyle, TypeDecl, View,
};

use crate::diagnostics::{SchemaError, span_error};
use crate::directives::FileDirectives;
use crate::line_helpers::{
    collect_lines_at, name_span_in_line, parse_doc_comment, split_config_entry, trimmed_span,
};

use self::attribute_run::{declaration_label, detached_group_error};
use self::blocks::{
    TransportLine, parse_body_block, parse_named_config_block, parse_transport_directive,
};
use self::directives::record_directive;
pub(crate) use self::directives::{directive_keyword, parse_path_directive};
use self::enum_body::parse_enum_body;
use self::fields::parse_fields;
use self::mcp::{extract_model_mcp, parse_mcp_block};
use self::models::parse_model_body;
use self::procedures::parse_procedure;
use self::queries::parse_query;
use self::topics::parse_topic;
use self::views::parse_view_block;

pub(crate) use self::parsed_file::{ParsedFile, expand_mixins};
pub(crate) use self::single_source::parse_schema_only;

/// Parse one file whose first byte sits at `base` of the schema's address
/// space (docs/design/multi-file-schemas.md section 9). Does not expand
/// mixins: that happens after every file is merged.
pub(crate) fn parse_file_at(source: &str, base: usize) -> Result<ParsedFile, SchemaError> {
    let lines = collect_lines_at(source, base);
    hidden_breaks::refuse_hidden_breaks(&lines)?;
    let mut cursor = 0usize;
    let mut pending_docs = Vec::new();

    let mut datasource = None;
    let mut auth = None;
    let mut mcp = None;
    let mut mixins = Vec::new();
    let mut models = Vec::new();
    let mut types = Vec::new();
    let mut enums = Vec::new();
    let mut procedures = Vec::new();
    let mut subscription_procedures = Vec::new();
    let mut topics = Vec::new();
    let mut views: Vec<View> = Vec::new();
    let mut queries: Vec<Query> = Vec::new();
    let mut transport: Option<TransportStyle> = None;
    let mut transport_line: Option<usize> = None;
    let mut cbor_only = false;
    let mut packed = false;
    let mut directives = FileDirectives::default();
    let mut declared_extensions: BTreeSet<ExtensionKind> = BTreeSet::new();
    let mut previous: Option<String> = None;

    while cursor < lines.len() {
        let line = &lines[cursor];
        if let Some(doc) = parse_doc_comment(line) {
            pending_docs.push(doc.to_owned());
            cursor += 1;
            continue;
        }
        if line.trimmed.is_empty() {
            pending_docs.clear();
            cursor += 1;
            continue;
        }
        if line.trimmed.starts_with("//") {
            pending_docs.clear();
            cursor += 1;
            continue;
        }
        // An attribute no signature directly above claims — see
        // `attribute_run` (GHSA-69g4-xvcm-vm2j).
        if line.trimmed.starts_with('@') {
            return Err(detached_group_error(&lines, cursor, previous.as_deref()));
        }
        if let Some(label) = declaration_label(line.trimmed) {
            previous = Some(label);
        }

        if line.trimmed.starts_with("datasource ") {
            let (block, next) = parse_named_config_block(&lines, cursor, "datasource")?;
            datasource = Some(Datasource {
                docs: std::mem::take(&mut pending_docs),
                name: block.name,
                name_span: name_span_in_line(line, line.trimmed, "datasource ")?,
                entries: block
                    .entries
                    .into_iter()
                    .map(|entry| {
                        let (key, value) = split_config_entry(&entry, line)?;
                        Ok(ConfigEntry { key, value })
                    })
                    .collect::<Result<Vec<_>, SchemaError>>()?,
                span: block.span,
            });
            cursor = next;
            continue;
        }

        if line.trimmed.starts_with("auth ") {
            let (name, body, span, next) = parse_body_block(&lines, cursor, "auth")?;
            auth = Some(AuthBlock {
                docs: std::mem::take(&mut pending_docs),
                name,
                name_span: name_span_in_line(line, line.trimmed, "auth ")?,
                fields: parse_fields(&body)?,
                span,
            });
            cursor = next;
            continue;
        }

        if line.trimmed.starts_with("mixin ") {
            let (name, body, span, next) = parse_body_block(&lines, cursor, "mixin")?;
            mixins.push(MixinDecl {
                docs: std::mem::take(&mut pending_docs),
                name: name.clone(),
                name_span: name_span_in_line(line, line.trimmed, "mixin ")?,
                fields: parse_fields(&body)?,
                span,
            });
            cursor = next;
            continue;
        }

        if line.trimmed.starts_with("model ") {
            let (name, body, span, next) = parse_body_block(&lines, cursor, "model")?;
            let (fields, attributes) = parse_model_body(&body)?;
            let (model_mcp, attributes) = extract_model_mcp(&name, attributes)?;
            models.push(Model {
                docs: std::mem::take(&mut pending_docs),
                name,
                name_span: name_span_in_line(line, line.trimmed, "model ")?,
                fields,
                attributes,
                span,
                mcp: model_mcp,
            });
            cursor = next;
            continue;
        }

        if line.trimmed.starts_with("type ") {
            let (name, body, span, next) = parse_body_block(&lines, cursor, "type")?;
            types.push(TypeDecl {
                docs: std::mem::take(&mut pending_docs),
                name,
                name_span: name_span_in_line(line, line.trimmed, "type ")?,
                fields: parse_fields(&body)?,
                span,
            });
            cursor = next;
            continue;
        }

        if line.trimmed.starts_with("enum ") {
            let (name, body, span, next) = parse_body_block(&lines, cursor, "enum")?;
            let body = parse_enum_body(&body)?;
            enums.push(EnumDecl {
                docs: std::mem::take(&mut pending_docs),
                name,
                name_span: name_span_in_line(line, line.trimmed, "enum ")?,
                variants: body.variants,
                reserved: body.reserved,
                open: body.open,
                span,
            });
            cursor = next;
            continue;
        }

        if line.trimmed.starts_with("extension ") {
            let (block, next) = parse_named_config_block(&lines, cursor, "extension")?;
            let kind = ExtensionKind::parse_name(&block.name).ok_or_else(|| {
                let expected = ExtensionKind::ALL
                    .iter()
                    .map(|kind| kind.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                span_error(
                    format!(
                        "unknown extension `{}` (expected one of: {expected})",
                        block.name
                    ),
                    block.span,
                )
            })?;
            directives.declare_extension(&mut declared_extensions, kind, &block);
            pending_docs.clear();
            cursor = next;
            continue;
        }

        if line.trimmed == "mcp {" {
            let docs = std::mem::take(&mut pending_docs);
            let (block, next) = parse_mcp_block(&lines, cursor, docs, mcp.as_ref())?;
            mcp = Some(block);
            cursor = next;
            continue;
        }

        if line.trimmed.starts_with("transport ") || line.trimmed == "transport" {
            let TransportLine {
                style,
                cbor_only: only,
                packed: switched,
            } = parse_transport_directive(line)?;
            if let Some(prev) = transport_line {
                return Err(SchemaError::new(
                    format!("duplicate `transport` directive (first declared on line {prev})"),
                    line.start..line.start + line.raw.len(),
                    line.number,
                ));
            }
            transport = Some(style);
            cbor_only = only;
            packed = switched;
            transport_line = Some(line.number);
            directives.transport_span = Some(trimmed_span(line));
            pending_docs.clear();
            cursor += 1;
            continue;
        }

        if record_directive(line, &mut directives)? {
            pending_docs.clear();
            cursor += 1;
            continue;
        }

        if line.trimmed.starts_with("procedure ") || line.trimmed.starts_with("mutation procedure ")
        {
            let (procedure, next) =
                parse_procedure(&lines, cursor, std::mem::take(&mut pending_docs))?;
            procedures.push(procedure);
            cursor = next;
            continue;
        }

        // Slice S4 (`docs/design/subscriptions-websocket.md` §3.2, §3.4).
        if line.trimmed.starts_with("subscription procedure ") {
            let (procedure, next) =
                parse_procedure(&lines, cursor, std::mem::take(&mut pending_docs))?;
            subscription_procedures.push(procedure);
            cursor = next;
            continue;
        }
        if line.trimmed.starts_with("topic ") {
            topics.push(parse_topic(line, std::mem::take(&mut pending_docs))?);
            cursor += 1;
            continue;
        }

        // Before `view `, and before the catch-all: `query ` is its own
        // top-level construct (cratestack#867), not a `procedure` variant
        // and not a parameterized `view` — see
        // `docs/design/declarative-custom-query.md` §1 for why sharing
        // either one was rejected.
        if line.trimmed.starts_with("query ") {
            let (query, next) = parse_query(&lines, cursor, std::mem::take(&mut pending_docs))?;
            queries.push(query);
            cursor = next;
            continue;
        }

        if line.trimmed.starts_with("view ") {
            let (view, next) = parse_view_block(&lines, cursor, std::mem::take(&mut pending_docs))?;
            views.push(view);
            cursor = next;
            continue;
        }

        return Err(SchemaError::new(
            format!("unsupported top-level declaration: {}", line.trimmed),
            line.start..line.start + line.raw.len(),
            line.number,
        ));
    }

    let schema = Schema {
        datasource,
        auth,
        config_blocks: Vec::new(),
        mixins,
        models,
        types,
        enums,
        procedures,
        views,
        queries,
        subscription_procedures,
        topics,
        transport: transport.unwrap_or_default(),
        cbor_only,
        packed,
        declared_extensions,
        mcp,
    };
    Ok(ParsedFile { schema, directives })
}

#[cfg(test)]
#[path = "../tests_cbor_only.rs"]
mod tests_cbor_only;
