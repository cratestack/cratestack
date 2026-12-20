//! The read-only reports of `cratestack contract digest|print|shape`.

use anyhow::{Result, bail};
use cratestack_core::{
    Schema, client_contract_digest, digest_hex, op_contract_digests, op_contract_json, wire_shape,
    wire_shapes,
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

/// The wire shapes: one op's canonical text, or every op's digest.
pub(super) fn shape_report(schema: &Schema, op: Option<&str>, json: bool) -> Result<String> {
    if let Some(key) = op {
        let shape = wire_shape(schema, key)?;
        return Ok(format!("{}\n", shape.canonical));
    }
    let keys: Vec<String> = op_contract_digests(schema)
        .into_iter()
        .map(|(k, _)| k)
        .collect();
    let shapes = wire_shapes(schema);
    if json {
        let ops: serde_json::Map<String, serde_json::Value> = keys
            .iter()
            .zip(&shapes)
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
        return Ok(format!(
            "{}\n",
            serde_json::to_string_pretty(&serde_json::json!({ "ops": ops }))?
        ));
    }
    let mut out = String::new();
    for (key, made) in keys.iter().zip(&shapes) {
        match made {
            Ok(s) => out.push_str(&format!("{}  {key}\n", digest_hex(&s.digest))),
            Err(e) => out.push_str(&format!("{:<64}  {key}  ({e})\n", "-")),
        }
    }
    Ok(out)
}
