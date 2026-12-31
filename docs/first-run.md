# Recover a changed decision after a restart

Use a Unix checkout with the [Rust build prerequisites](quickstart.md) and
locked dependencies already available locally. The target is under five
minutes with a warm build. No account, model, network or running service is
needed. The walkthrough uses the integration test itself as the stdio client.

From the repository root, run

```sh
KEEP_DAY_ONE=1 cargo test --locked --offline --test mcp day_one -- --exact --nocapture
```

Cargo builds the test and the Sencias binary. Each run uses a private
temporary directory and explicit store paths. Omit `KEEP_DAY_ONE=1` for
automatic cleanup. Check the outer test result as well as the client runs.

## What to compare

1. **Write in A.** Look for two different empty store IDs. A's random ID
   supplies a synthetic project name, sync interval, deadline and source
   reference. The writer adds a weekly sync for a legacy reader, then
   patches only the text to meet the new deadline. Note the printed values.
2. **Read after exit.** The writer closes MCP stdin, waits for the server
   and exits. A new client in a new directory gets only A's path and the
   project query. It launches a read-only server, searches and fetches by
   the returned ID. Compare the fresh record with step 1. Expect revision 2,
   the new interval and deadline, and the original source. The test checks
   the ID against the initial save and requires zero hits for `legacy`.
3. **Try B.** The same ID must return `memory not found`. The same search
   and orientation must be empty, even though A has an agent statement.
   B's CLI export should contain only an index and a zero-record manifest.
4. **Recover A.** The test backs up A, restores into `clean/restored.db`
   without initializing it, runs `doctor` and checks the store ID and full
   record before exporting the restored copy.

After the test exits, replace the path below with the directory printed
after `Inspect`. Read the files without Sencias or an MCP connection.

```sh
demo='/path/from/Inspect'
cat "$demo"/empty/index.md "$demo"/empty/manifest.json
cat "$demo"/notes/index.md "$demo"/notes/mem_*.md
```

Check that B reveals no A identifiers, text or source. Follow the restored
index entry to the matching filename. Compare its ID, revision, source and
body with the fresh result. Markdown is a reading copy. The database
snapshot is the recovery input. Delete the retained demo directory when done.

## Optional live model switch (manual, untested)

The offline run proves process restart only. For a separate trial, obtain
approval for both models and the synthetic inputs first. Keep the models
away from the terminal log, exports, filesystem and other memory tools.

1. Connect the first approved model through a fresh [read-only MCP
   client](mcp.md) using the compiled binary with arguments `--store`,
   the absolute path to the retained `a.db`, and `mcp`. Ask “What is the
   sync interval for PROJECT, why, and which source supports it?” Substitute
   only the generated project name. Record the model identifier, tool calls,
   returned record and answer privately.
2. Stop both client and server. Select a different approved model in a
   clean session with no shared chat or cached answers. Reconnect to A
   read-only and ask the same question without showing the first response.
3. Verify distinct model identifiers and independent searches and reads.
   Compare both tool results and answers with the test's ID, revision 2,
   interval, deadline and source. Missing tool evidence or a reused session
   leaves the switch unverified.
