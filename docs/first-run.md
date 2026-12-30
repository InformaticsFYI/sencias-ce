# Can a new session recover a changed decision?

Preview acceptance scenario, not a list of shipped features. Use disposable stores and synthetic data. Pick a different project name and reason on each run so a canned answer cannot pass.

## First executable

Proposed commands, with the directory supplied by the operator:

```sh
sencias --store ./a.db init
sencias --store ./a.db status
sencias --store ./a.db doctor
sencias --store ./b.db init
```

Each command is a new process. Compare IDs: A stays the same after another `init`, B differs. Try `doctor` on a missing path and on a damaged copy. Both must fail without creating or replacing anything. Check A again.

## First memory client

See the [record contract and CLI acceptance script](memory-record.md).

1. In A, record “Orchard exports CSV for the old reader” with source `design-1`. Keep the returned memory ID.
2. Correct the same decision to “Orchard exports JSON to preserve nested fields” using a text patch. Keep `design-1` as the original source. Exit the client.
3. Start a fresh client on A without chat history. Ask what Orchard exports and why. Check the retrieved record, not just the answer: same ID, JSON, nested fields, `design-1`, revision 2. A search for the retired reason must not return it as current.
4. Repeat in B, including a direct lookup by the known ID. Neither the decision nor its source should appear. A tool request that tries to switch stores must fail.

A changed model is a separate demonstration. Restarting the same client proves persistence, not model independence.
