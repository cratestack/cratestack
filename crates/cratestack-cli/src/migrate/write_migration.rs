//! Writing one migration directory: `up.sql`, `down.sql`, and an optional
//! `up.pre.sql` scaffold that never overwrites an operator's file.

use std::fs;
use std::io;
use std::path::Path;

use anyhow::{Context, Result};

/// Writes the files of one migration into `directory`.
pub(super) fn write_migration(
    directory: &Path,
    up: &str,
    down: &str,
    up_pre: Option<&str>,
) -> Result<()> {
    fs::create_dir_all(directory).with_context(|| format!("creating {}", directory.display()))?;
    let up_path = directory.join("up.sql");
    let down_path = directory.join("down.sql");
    fs::write(&up_path, up).with_context(|| format!("writing {}", up_path.display()))?;
    fs::write(&down_path, down).with_context(|| format!("writing {}", down_path.display()))?;
    if let Some(up_pre) = up_pre {
        let up_pre_path = directory.join("up.pre.sql");
        // Create-new, never truncate. `migrate diff` writes a fresh
        // timestamped directory every run, so a collision here means
        // something already put a file at this path — and that file is
        // hand-authored backfill SQL by definition. Losing it silently
        // to a scaffold full of TODO comments is the one failure mode
        // this file must not have.
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&up_pre_path)
        {
            Ok(mut file) => io::Write::write_all(&mut file, up_pre.as_bytes())
                .with_context(|| format!("writing {}", up_pre_path.display()))?,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                eprintln!(
                    "migrate diff: {} already exists — keeping it, scaffold not written",
                    up_pre_path.display()
                );
            }
            Err(error) => {
                return Err(error).with_context(|| format!("creating {}", up_pre_path.display()));
            }
        }
    }
    Ok(())
}
