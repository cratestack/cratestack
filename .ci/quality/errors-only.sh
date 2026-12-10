#!/usr/bin/env bash
# Print a SARIF 2.1.0 document on stdout with every non-ERROR result removed.
# Usage: errors-only.sh <in.sarif>
#
# A result's level is its own `level`, else its rule's
# `defaultConfiguration.level` (looked up by `ruleIndex` or `ruleId`), else
# "warning" — the SARIF defaulting order. semgrep sets the level only on the
# rule, so filtering on `result.level` alone would drop every finding,
# errors included. Used by quality.yml to keep reviewdog's annotation cap
# (cratestack#971) from failing fork PRs.
set -euo pipefail
jq '.runs |= map(
  (.tool.driver.rules // []) as $rules
  | .results |= map(
      . as $r
      | select(
          ($r.level
            // (if $r.ruleIndex != null then $rules[$r.ruleIndex].defaultConfiguration.level else null end)
            // ($rules | map(select(.id == $r.ruleId)) | .[0].defaultConfiguration.level)
            // "warning") == "error")))' "$1"
