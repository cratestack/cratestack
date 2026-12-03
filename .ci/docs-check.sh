#!/usr/bin/env bash
# Docs size check: no Markdown page over 2,400 words (about a 10-minute read), and the agent
# guides (AGENTS.md, CLAUDE.md) within their word budget.
#
# A longer page is split by topic, or its long form moves to the maintainers' context
# repository (docs/design/README.md says where the design notes went). Not checked: changelogs,
# licence texts, vendored skills (.claude/skills/), node_modules, and test snapshots and fixtures,
# which are data rather than docs.
#
# The agent guides are checked by .ci/context-budget.mjs (400 words each; with --strict, lines
# that look like evidence, such as run ids, commit hashes or ticket references, also fail).
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

max=2400
over=0
while IFS= read -r f; do
  words=$(wc -w < "$f" | tr -d ' ')
  if [ "$words" -gt "$max" ]; then
    echo "::error file=$f::$f has $words words; the limit is $max. Split it by topic."
    over=$((over + 1))
  fi
done < <(git ls-files '*.md' \
  | grep -Ev '(^|/)(CHANGELOG|LICEN[CS]E)[^/]*$|(^|/)node_modules/|(^|/)\.claude/skills/|(^|/)(__)?snapshots?(__)?/|(^|/)fixtures?/')

if [ "$over" -gt 0 ]; then
  echo "$over page(s) over $max words" >&2
  exit 1
fi
echo "every page is within $max words"

node .ci/context-budget.mjs --strict AGENTS.md CLAUDE.md
