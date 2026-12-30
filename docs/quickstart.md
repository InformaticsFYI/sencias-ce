# Check a local store

Use Rust 1.94 or later and a C compiler for bundled SQLite. From the repository root:

```sh
cargo build --locked --release
bin=target/release/sencias
"$bin" init
"$bin" status
"$bin" doctor --json
```

The first command after the build creates `~/.sencias/store.sqlite3` if absent. Each invocation should show the same store ID. Running `init` again checks the existing store without resetting it. No service needs to stay running.

For a separate store, pass `--store ./demo.db` on every invocation. Only `init` creates it. If `doctor` reports an error, check the selected path and preserve the file before attempting recovery. It does not repair the file.
