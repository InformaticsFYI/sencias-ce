# One local store per session

Sencias CE starts with a single Rust package. The CLI selects a store and presents results. Library code owns the database and checks it before use. The [stdio MCP adapter](docs/mcp.md) shares the CLI's transaction logic. The memory service needs no listener, account or model credentials.

## Who selects the store?

The operator supplies `--store FILE` or uses the local default. Bind that choice once at launch. An explicit path that fails never selects the default instead. Only `init` creates a store. Repeating it must preserve the store ID and existing data. `status` reads metadata; `doctor` checks integrity. Neither repairs or creates anything.

Return a nonzero exit status on failure. Keep machine-readable results separate from diagnostics. Include a stable store ID in successful store results so the caller can confirm the target without relying on filenames.

The agent may use only operations enabled by the operator. A tool argument or remembered instruction cannot redirect the process, grant access or authorize a restore. Separate files prevent accidental mixing, not access by another process with the same filesystem permissions. Use OS isolation for untrusted clients.

## Storage decision

Start with bundled SQLite through rusqlite. It gives us transactions for schema changes and a consistent engine in the binary, at the cost of compiling native code. Use a versioned schema and refuse unknown or newer stores. Prefer native full-text search and consistent snapshots over separate search and backup services as those features arrive.

A system SQLite build would reduce the bundled code but leave features dependent on the host. A replication-capable engine such as libSQL merits another look if a real sync requirement appears. Neither replication nor a pluggable storage layer is required for the [first-run walkthrough](docs/first-run.md).
