use cratestack_core::{ConfigBlock, SourceSpan, TransportStyle};

use crate::diagnostics::SchemaError;
use crate::line_helpers::{Line, span_from_lines};

/// The `transport` line: the style, and whether the `cbor_only` option
/// followed it (`transport rpc cbor_only`).
pub(super) fn parse_transport_directive(
    line: &Line<'_>,
) -> Result<(TransportStyle, bool), SchemaError> {
    let rest = line.trimmed.strip_prefix("transport").unwrap_or("").trim();
    let (rest, cbor_only) = match rest.split_once(char::is_whitespace) {
        Some((style, option)) if option.trim() == "cbor_only" => (style, true),
        _ => (rest, false),
    };
    let whole = line.start..line.start + line.raw.len();
    if cbor_only && rest != "rpc" {
        return Err(SchemaError::new(
            format!(
                "`cbor_only` is an option of `transport rpc`, not of `transport {rest}`: the \
                 REST binding negotiates JSON per route and has no CBOR-only form"
            ),
            whole,
            line.number,
        ));
    }
    if rest.is_empty() {
        return Err(SchemaError::new(
            "expected transport style after `transport` (one of: rest, rpc)",
            line.start..line.start + line.raw.len(),
            line.number,
        ));
    }
    match rest {
        "rest" => Ok((TransportStyle::Rest, false)),
        "rpc" => Ok((TransportStyle::Rpc, cbor_only)),
        // `grpc` is called out by name rather than falling into the generic
        // arm below: it was a supported transport through 0.8.4, so a schema
        // still declaring it is a migrating consumer, not a typo, and the
        // generic "unknown transport style" text would send them looking for
        // a spelling mistake. Mirrors the `@pb` treatment in
        // `validate::removed_attributes`.
        "grpc" => Err(SchemaError::new(
            "`transport grpc` is no longer supported: protobuf/gRPC support was removed in \
             0.8.5 (see docs/adr/0017-remove-grpc-protobuf.md). Migrate the schema to \
             `transport rest` or `transport rpc` and regenerate its clients",
            line.start..line.start + line.raw.len(),
            line.number,
        )),
        other => Err(SchemaError::new(
            format!("unknown transport style `{other}` (expected one of: rest, rpc)"),
            line.start..line.start + line.raw.len(),
            line.number,
        )),
    }
}

pub(super) fn parse_named_config_block(
    lines: &[Line<'_>],
    start: usize,
    keyword: &str,
) -> Result<(ConfigBlock, usize), SchemaError> {
    let header = &lines[start];
    let prefix = format!("{keyword} ");
    let remainder = header.trimmed.strip_prefix(&prefix).ok_or_else(|| {
        SchemaError::new(
            format!("expected {keyword} declaration"),
            header.start..header.start + header.raw.len(),
            header.number,
        )
    })?;
    let name = remainder.strip_suffix('{').map(str::trim).ok_or_else(|| {
        SchemaError::new(
            format!("expected {keyword} block header ending with '{{'"),
            header.start..header.start + header.raw.len(),
            header.number,
        )
    })?;
    let (entries, next) = collect_block_entries(lines, start)?;

    Ok((
        ConfigBlock {
            docs: Vec::new(),
            name: name.to_owned(),
            entries,
            span: span_from_lines(header, &lines[next - 1]),
        },
        next,
    ))
}

pub(super) fn parse_body_block<'a>(
    lines: &'a [Line<'a>],
    start: usize,
    keyword: &str,
) -> Result<(String, Vec<Line<'a>>, SourceSpan, usize), SchemaError> {
    let header = &lines[start];
    let prefix = format!("{keyword} ");
    let remainder = header.trimmed.strip_prefix(&prefix).ok_or_else(|| {
        SchemaError::new(
            format!("expected {keyword} declaration"),
            header.start..header.start + header.raw.len(),
            header.number,
        )
    })?;
    let name = remainder.strip_suffix('{').map(str::trim).ok_or_else(|| {
        SchemaError::new(
            format!("expected {keyword} block header ending with '{{'"),
            header.start..header.start + header.raw.len(),
            header.number,
        )
    })?;

    let mut body = Vec::new();
    let mut cursor = start + 1;
    while cursor < lines.len() {
        let line = &lines[cursor];
        if line.trimmed == "}" {
            return Ok((
                name.to_owned(),
                body,
                span_from_lines(header, line),
                cursor + 1,
            ));
        }
        body.push(line.clone());
        cursor += 1;
    }

    Err(SchemaError::new(
        format!("unterminated {keyword} block"),
        header.start..header.start + header.raw.len(),
        header.number,
    ))
}

fn collect_block_entries(
    lines: &[Line<'_>],
    start: usize,
) -> Result<(Vec<String>, usize), SchemaError> {
    let mut entries = Vec::new();
    let mut cursor = start + 1;
    while cursor < lines.len() {
        let line = &lines[cursor];
        if line.trimmed == "}" {
            return Ok((entries, cursor + 1));
        }
        if !line.trimmed.is_empty() && !line.trimmed.starts_with("//") {
            entries.push(line.trimmed.to_owned());
        }
        cursor += 1;
    }

    let header = &lines[start];
    Err(SchemaError::new(
        "unterminated config block",
        header.start..header.start + header.raw.len(),
        header.number,
    ))
}
