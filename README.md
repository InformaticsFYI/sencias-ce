# sencias-ce

**Unreleased preview.** Sencias CE is a Rust CLI that stores agent memory
in local SQLite files. From source, start with the [offline walkthrough](docs/first-run.md).
It uses synthetic data to revise a decision, find it after a process restart,
check a second store and restore a backup. It uses no live model.

## Using the internal archive instead?

**Unsigned, not notarized. Do not distribute.** Follow the [verification steps](docs/packaging.md#check-an-internal-build)
before extraction. Stop on any OS warning. From the extracted directory,
try this synthetic example without Rust:

```sh
(
  set -e
  dir=$(mktemp -d ./demo.XXXXXX)
  db="$dir/store.db"
  ./sencias --store "$db" init
  ./sencias --store "$db" doctor
  ./sencias --store "$db" memory add '{"type":"decision","text":"Kite chose rail to avoid fog.","source":{"kind":"note","ref":"kite-7"}}'
  ./sencias --store "$db" memory search Kite --json
)
```

The last command starts a new process. Expect one result with the same ID,
reason and `kite-7` source. The private demo directory stays beside the binary.
This checks CLI recall, not [MCP client continuity](docs/mcp.md).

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
