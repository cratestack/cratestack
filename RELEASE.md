# Release process

The release runbook moved to the maintainers' private context repository on 2026-12-03.

The preferred path is the "Prepare Release" workflow (`prepare-release.yml`): it opens the bump
pull request, and merging it tags (`cut-release-tag.yml`) and publishes (`release-cli.yml`).
`just release VERSION` is the local fallback. More in [build and test the workspace](docs/build-and-test.md).
