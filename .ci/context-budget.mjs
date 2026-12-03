#!/usr/bin/env node
// Copied unmodified below this line from vaam-apps/aa-ssdlc, skills/aa-context-budget/scripts/context-budget.mjs
// (Apache-2.0), the aa-context-budget skill. .ci/docs-check.sh runs it on AGENTS.md and CLAUDE.md.
// Word budget for the files an agent loads on every turn. Node standard library only.
//
//   node context-budget.mjs [--max N] [--strict] [--allow-prefix P]... [FILE...]
//
// FILE defaults to AGENTS.md and CLAUDE.md in the current directory; a symlink
// and its target count once. Over --max words (default 400) exits 1.
// Lines that look like status or evidence (run and job ids, "verified <date>",
// commit hashes, ticket references such as ANR-1102) are reported: they belong in a reference
// page. Under --strict they also exit 1.
// A decision or standard id (ADR-0023, RFC-2119, CVE-2026-1234) is not a ticket:
// ADR, AD, RFC, ISO, CVE, GHSA, SP and UTF are skipped. --allow-prefix P skips
// another prefix, and can repeat.

import { existsSync, readFileSync, realpathSync } from 'node:fs';

const args = process.argv.slice(2);
let max = 400;
let strict = false;
const allowed = new Set(['ADR', 'AD', 'RFC', 'ISO', 'CVE', 'GHSA', 'SP', 'UTF']);
const files = [];
for (let i = 0; i < args.length; i++) {
  if (args[i] === '--max') max = Number(args[++i]);
  else if (args[i] === '--strict') strict = true;
  else if (args[i] === '--allow-prefix') {
    if (!args[i + 1]) {
      console.error('--allow-prefix needs a prefix');
      process.exit(2);
    }
    allowed.add(args[++i].toUpperCase());
  }
  else if (args[i] === '--help' || args[i] === '-h') {
    console.log('usage: context-budget.mjs [--max N] [--strict] [--allow-prefix P]... [FILE...]');
    process.exit(0);
  } else files.push(args[i]);
}
if (!Number.isInteger(max) || max < 1) {
  console.error('--max needs a positive integer');
  process.exit(2);
}
if (files.length === 0) files.push(...['AGENTS.md', 'CLAUDE.md'].filter((f) => existsSync(f)));
if (files.length === 0) {
  console.error('no AGENTS.md or CLAUDE.md here, and no file given');
  process.exit(2);
}

const evidence = [
  [/\b(run|job)\s+#?\d{7,}/i, 'a CI run or job id'],
  [/\bverified\s+\d{4}-\d{2}-\d{2}/i, 'a verification date'],
  [/\b(?=[0-9a-f]*\d)(?=[0-9a-f]*[a-f])[0-9a-f]{7,40}\b/, 'a commit hash'],
  [
    (line) => [...line.matchAll(/\b([A-Z]{2,})-\d+\b/g)].some((m) => !allowed.has(m[1])),
    'a ticket reference',
  ],
];

let over = 0;
let noted = 0;
for (const file of [...new Set(files.map((f) => realpathSync(f)))]) {
  const text = readFileSync(file, 'utf8');
  const words = text.split(/\s+/).filter((w) => /\w/.test(w)).length;
  const verdict = words > max ? 'OVER' : 'ok';
  if (words > max) over++;
  console.log(`${file}: ${words}/${max} words: ${verdict}`);
  text.split('\n').forEach((line, i) => {
    for (const [re, what] of evidence) {
      if (typeof re === 'function' ? re(line) : re.test(line)) {
        noted++;
        console.log(`${file}:${i + 1}: ${what}: move it to a reference page`);
        break;
      }
    }
  });
}
process.exit(over > 0 || (strict && noted > 0) ? 1 : 0);
