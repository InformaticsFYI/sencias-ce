# sencias-ce

**Unreleased preview.** Sencias CE is a Rust CLI that stores agent memory
in local SQLite files. Start with the [offline walkthrough](docs/first-run.md).
It uses synthetic data to revise a decision, find it after a process restart,
check a second store and restore a backup. It uses no live model.

## What you can do in this checkout

- [Build from source and check a store](docs/quickstart.md). Select a file
  with `--store`, inspect it with `status` and check integrity with `doctor`.
- [Orient a session](docs/quickstart.md#orient-a-new-session-offline) with
  revisioned statements about the agent, principal and organization.
  Treat stored text as unverified data.
- [Save and search memories](docs/memory-record.md) with source references.
  Search by text or tag, correct text or tags, and remove unprotected records.
- [Connect a local MCP client](docs/mcp.md) over stdio on Unix. The server
  opens one store read-only by default. Memory writes and revisions to
  existing agent statements require separate launch flags.
- [Export Markdown](docs/quickstart.md#read-and-edit-memories-offline) for
  reading. Export skips protected memories. For [recovery](docs/quickstart.md#move-or-recover-a-store),
  keep a private database backup and restore it to a new path.

The [internal v0.1.0 package](docs/packaging.md) is unsigned and has no
Apple notarization. Do not distribute it. If macOS blocks it, leave the
protections in place and build from reviewed source instead.

See the [roadmap](ROADMAP.md) for planned work and the [changelog](CHANGELOG.md)
for what has landed.

[Contributing](CONTRIBUTING.md) · [Governance](GOVERNANCE.md) · [Security](SECURITY.md) · [Apache 2.0 license](LICENSE)
