# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.
The instructions for every agent are in [AGENTS.md](AGENTS.md), imported here:

@AGENTS.md

Code comments cite sections this file held until 2026-12-03. "Commands", "Critical test gotcha" and
the Linux prerequisite are in [docs/build-and-test.md](docs/build-and-test.md). "Architecture" is in
[docs/facades.md](docs/facades.md), [docs/decimal-backends.md](docs/decimal-backends.md) and
[arc42 section 5](docs/architecture/05-building-block-view.md). "Conventions", including the
200-LoC ceiling, is in [docs/conventions.md](docs/conventions.md).

<!-- BEGIN: AI Governance stanza (managed by ADORSYS-GIS/ai-governance) -->
## AI Governance

AI may accelerate the work, but humans own intent, verification, and consequences.
AI output is not truth: review AI-generated code as untrusted, and never submit work you cannot explain.

When opening issues or pull requests in this repo:

- Use the provided **issue forms** (Epic, User Story, Dev Ticket) and the **pull request template** — do not open blank issues/PRs.
- Fill in the **AI Usage Declaration** honestly (what AI was used for, what you verified).
- Include a **source-of-truth link** (a URL or `#123` reference). No source of truth means the work is not ready.
- Provide **verification evidence** (commands, logs, links, or checked verification boxes). No evidence means it is not done.

Source of truth and full doctrine: https://adorsys-gis.github.io/ai-governance/
This stanza is intentionally thin — read the site; do not duplicate the doctrine here.
<!-- END: AI Governance stanza -->
