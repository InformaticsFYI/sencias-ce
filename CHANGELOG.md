# Changelog

## Unreleased

- Added a local SQLite CLI with explicit store selection, JSON output,
  integrity checks and [backup and restore](docs/quickstart.md#move-or-recover-a-store)
  to new files.
- Added identity revision history and session orientation, plus
  [sourced memory records](docs/memory-record.md) with text and tag search,
  updates, removal and Markdown export. Protected records are excluded
  from export and cannot be updated or removed.
- Added a [Unix stdio MCP server](docs/mcp.md) with read-only defaults and
  separate opt-ins for memory writes and agent revisions.
- Added a [synthetic offline walkthrough](docs/first-run.md) covering
  process restart, store isolation and recovery.
- Added [internal preview packaging](docs/packaging.md) with SHA-256
  checksums. The v0.1.0 preview is unsigned and unnotarized.
- Added an overview of Sencias CE and guidance for contributors and reviewers.
