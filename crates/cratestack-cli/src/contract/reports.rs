//! The read-only reports of `cratestack contract digest|print|shape`.

use anyhow::{Result, bail};
use cratestack_core::{
    Schema, client_contract_digest, digest_hex, op_contract_digests, op_contract_json, wire_shapes,
};

pub(super) fn digest_report(schema: &Schema, json: bool) -> Result<String> {
    let table = op_contract_digests(schema);
    let client = digest_hex(&client_contract_digest(schema));
    if json {
        let ops: serde_json::Map<String, serde_json::Value> = table
            .into_iter()
            .map(|(key, digest)| (key, digest_hex(&digest).into()))
            .collect();
        let doc = serde_json::json!({ "client_contract": client, "ops": ops });
        return Ok(format!("{}\n", serde_json::to_string_pretty(&doc)?));
    }
    let mut out = format!("client contract  {client}\n");
    for (key, digest) in &table {
        out.push_str(&format!("{}  {key}\n", digest_hex(digest)));
    }
    Ok(out)
}

pub(super) fn print_report(schema: &Schema, op: &str) -> Result<String> {
    match op_contract_json(schema, op) {
        Some(json) => Ok(json),
        None => {
            let known: Vec<String> = op_contract_digests(schema)
                .into_iter()
                .map(|(k, _)| k)
                .collect();
            bail!("no op `{op}` in this schema; ops: {}", known.join(", "))
        }
    }
}

/// The wire shapes: one op's canonical text and digest, or every op's digest.
///
/// With `--op`, an op whose shape cannot be made is an error (exit 2): the shape
/// was asked for. A listing gives every op that has one, says in a line why each
/// of the others has none, and is still a success: what it printed is right.
/// What `contract shape` prints: the listing or the text on stdout, and, apart from
/// it, a note on stderr, so that a script can read the listing.
#[derive(Debug)]
pub(super) struct ShapeReport {
    pub(super) out: String,
    pub(super) note: Option<String>,
}

impl ShapeReport {
    fn text(out: String) -> Self {
        Self { out, note: None }
    }
}

pub(super) fn shape_report(schema: &Schema, op: Option<&str>, json: bool) -> Result<ShapeReport> {
    let shapes = wire_shapes(schema);
    if let Some(key) = op {
        let Some((_, made)) = shapes.iter().find(|(k, _)| k == key) else {
            let known: Vec<&str> = shapes.iter().map(|(k, _)| k.as_str()).collect();
            bail!("no op `{key}` in this schema; ops: {}", known.join(", "))
        };
        let shape = made
            .as_ref()
            .map_err(|e| anyhow::anyhow!("op `{key}` has no wire shape: {e}"))?;
        if json {
            let doc = serde_json::json!({
                "key": key, "digest": digest_hex(&shape.digest), "shape": shape.canonical,
            });
            return Ok(ShapeReport::text(format!(
                "{}\n",
                serde_json::to_string_pretty(&doc)?
            )));
        }
        return Ok(ShapeReport::text(format!("{}\n", shape.canonical)));
    }
    if json {
        let ops: serde_json::Map<String, serde_json::Value> = shapes
            .iter()
            .map(|(key, made)| {
                let entry = match made {
                    Ok(s) => {
                        serde_json::json!({ "digest": digest_hex(&s.digest), "shape": s.canonical })
                    }
                    Err(e) => serde_json::json!({ "error": e.to_string() }),
                };
                (key.clone(), entry)
            })
            .collect();
        let doc = serde_json::json!({ "ops": ops });
        return Ok(ShapeReport::text(format!(
            "{}\n",
            serde_json::to_string_pretty(&doc)?
        )));
    }
    let mut out = String::new();
    let mut without = 0;
    for (key, made) in &shapes {
        match made {
            Ok(s) => out.push_str(&format!("{}  {key}\n", digest_hex(&s.digest))),
            Err(e) => {
                without += 1;
                out.push_str(&format!("{:<64}  {key}  ({e})\n", "-"));
            }
        }
    }
    let note = (without > 0).then(|| {
        format!(
            "note: {without} op{} above {} no wire shape that can be made yet (the exit code is 0)",
            if without == 1 { "" } else { "s" },
            if without == 1 { "has" } else { "have" },
        )
    });
    Ok(ShapeReport { out, note })
}
