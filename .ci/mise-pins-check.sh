#!/usr/bin/env bash
# mise pin agreement check: every tool `mise.toml` pins has the version CI
# installs. Rules are in `.ci/mise_pins_check.py`'s docstring.
#
# Run locally via `just verify-mise-pins`.
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$script_dir/.."

if ! command -v python3 > /dev/null; then
  echo "python3 not found on PATH" >&2
  exit 1
fi

python3 "$script_dir/mise_pins_check.py"
