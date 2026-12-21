//! The dispatch of `cratestack contract`.

use anyhow::{Result, bail};

use super::reports::{digest_report, print_report, shape_report};
use super::{ContractAction, lock_cmd, ops_cmd};
use crate::cli_support::parse_schema_or_render;

pub(super) fn dispatch(action: ContractAction) -> Result<()> {
    match action {
        ContractAction::Digest { schema, json } => {
            print!(
                "{}",
                digest_report(&parse_schema_or_render(&schema)?, json)?
            );
            Ok(())
        }
        ContractAction::Print { schema, op } => {
            println!("{}", print_report(&parse_schema_or_render(&schema)?, &op)?);
            Ok(())
        }
        ContractAction::Shape { schema, op, json } => {
            let report = shape_report(&parse_schema_or_render(&schema)?, op.as_deref(), json)?;
            print!("{}", report.out);
            if let Some(note) = report.note {
                eprintln!("{note}");
            }
            Ok(())
        }
        ContractAction::Ops { schema, json } => ops_cmd::run(&schema, json),
        ContractAction::Lock {
            schema,
            lock,
            note,
            date,
        } => {
            let date = date.unwrap_or_else(|| {
                cratestack_core::DateTime::now()
                    .to_civil_utc()
                    .strftime("%Y-%m-%d")
                    .to_string()
            });
            finish(lock_cmd::lock(
                &parse_schema_or_render(&schema)?,
                &lock,
                &note,
                &date,
            )?)
        }
        ContractAction::Check { schema, lock, json } => {
            let schema = match parse_schema_or_render(&schema) {
                Ok(schema) => schema,
                Err(error) if json => return finish(lock_cmd::json_tool_error(&error, None)),
                Err(error) => return Err(error),
            };
            finish(lock_cmd::check(&schema, &lock, json)?)
        }
        ContractAction::Prune {
            lock,
            op,
            before,
            keep,
            generation,
        } => {
            let what = match (op, before, keep, generation) {
                (Some(op), ..) => lock_cmd::Prune::Op(op),
                (_, Some(date), ..) => lock_cmd::Prune::Before(date),
                (_, _, Some(keep), _) => lock_cmd::Prune::Keep(keep),
                (.., Some(prefix)) => lock_cmd::Prune::Generation(prefix),
                _ => bail!("give one of --op, --before, --keep, --generation"),
            };
            finish(lock_cmd::prune(&lock, what)?)
        }
    }
}

/// Print the report; a failed verdict exits 1, like `check` and `diff`, and
/// a tool error 2.
fn finish(outcome: lock_cmd::Outcome) -> Result<()> {
    print!("{}", outcome.text);
    match outcome.exit_code() {
        0 => Ok(()),
        code => std::process::exit(code),
    }
}
