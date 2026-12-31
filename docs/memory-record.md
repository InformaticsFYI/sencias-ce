# Memory record v1 (proposal for #8)

A user can recover a project decision after restarting, correct it once, and
find only the corrected wording. The interchange format is UTF-8 JSON. An
authorized client can use the local CLI or implement this contract against its
own storage. Neither a paid runtime nor a shared database is required.

## Synthetic enriched record

```json
{
  "version": 1,
  "id": "mem_a17",
  "revision": 1,
  "type": "decision",
  "text": "Project Kite chose Cedar for the export format.",
  "tags": ["kite", "exports"],
  "created_at": "2026-01-10T12:00:00Z",
  "updated_at": "2026-01-10T12:00:00Z",
  "source": {"kind": "note", "ref": "kite-review-4", "author": "agent_7"},
  "scope": {"project": "kite", "principal": "principal_3"},
  "access": {"read": ["owner"], "write": ["owner"]},
  "relationships": [{"kind": "supersedes", "id": "mem_a16"}],
  "protected": false,
  "recall_pinned": true,
  "d_score": 0.32,
  "salience": 0.85,
  "actionable": true,
  "metadata": {"kite": {"review_round": 4, "labels": ["approved"]}}
}
```

`version` identifies the contract. The store assigns an opaque stable ID,
revision 1 and UTC RFC 3339 timestamps. IDs are never reused. Type is a
nonblank category. Tags are unique nonblank strings. Compare both tags and queries after trimming
outer whitespace and folding ASCII A–Z to lowercase. Keep tag spelling and
order in responses. For example, `Blue` and ` blue ` are duplicates, while
`Été` and `été` are distinct. Source records origin,
not the last editor. Scope limits applicability. Relationships name local IDs
without granting access to their targets. Metadata carries inert namespaced
JSON. Scores are independent optional finite numbers. Preserve the producer's
`d_score` separately from recall importance (`salience`). Never derive one from
the other. Pinning expresses a recall preference. Protection blocks even
otherwise permitted ordinary edits and removals. Actionability suggests
possible follow-up and grants no authority to execute anything.

## Local v1 policy

One selected file is one trust boundary. The local caller acts as its owner;
no flag, identity statement or input field authenticates a different caller.
This is CLI policy, not protection against direct file access. Scope is
descriptive within this boundary, never a grant. Use distinct stores for
distinct trust domains. Absent access means owner only. The only supported
explicit policy is the owner-only object shown above. Reject other policies
on creation. Treat stored unresolved restrictions as absent records before
checking protection, limiting results or computing counts and `has_more`.

Source accepts only `kind`, `ref` and optional `author`. Scope accepts optional
`project` and `principal`. Each relationship requires exactly `kind` and `id`.
These members are nonblank strings. Metadata is an object. Reject keys starting
with `$serde_json::private::` and values nested more than 100 levels deep.
Scores must be within finite double range. Keep their JSON precision on disk.

The owner may add type, text, source, tags, scope, access, relationships,
protected, recall_pinned, d_score, salience, actionable and metadata. Version
defaults to 1 and must equal 1. Reject supplied IDs, revisions and timestamps.
Flags default to false. No import or unprotect operation is implied. The
example is a response: omit system fields on add and use the returned ID
and timestamps in the walkthrough. Source describes revision 1, not editors.

Lossless means equal JSON values including exact numbers, array order, Unicode,
null versus omission and nested containers; object key order does not matter.
Reject duplicate keys at any depth and numbers that cannot be preserved.
Check nested nulls, 9007199254740993 and a long decimal through text-only
and tags-only edits after restart, or demonstrate explicit refusal before save.

## CLI and write boundary

Use `sencias --store FILE --json memory` followed by an operation below. Resolve
the selected store once. Return its `store_id` alongside `ok` and the result.
Treat the pair (store ID, record ID) as the client reference. No record field,
source, link or metadata can redirect an operation, cause a fetch or change
the acting principal. Check trusted caller permissions and record restrictions
before returning records, IDs, snippets or counts. Deny access if restrictions
cannot be enforced. An inaccessible ID looks absent.

- `add JSON` requires type, nonblank text and source (nonblank `kind` and `ref`).
  Tags default to an empty array. Apply the selected store's trusted access
  policy. Ordinary callers cannot supply system fields or grant themselves
  access. Enriched creation requires permission for every supplied field.
- `get ID` returns the current record. Add and update also return the complete
  committed record, including enriched fields.
- `update ID PATCH` accepts a nonempty JSON object containing only text and/or
  tags. Replace only supplied fields. An explicit empty tag array clears tags.
  Merge against the current record inside the write transaction.
- `remove ID` returns the removed ID. Reject ordinary update and remove on a
  protected record, including attempts to clear protection in the same write.
- `list` and `search QUERY` return `records`, returned `count` and `has_more`.
  Apply store, access and match filters before ordering and limiting. Default
  to 20 records, accept `--limit` from 1 to 100, and order by updated time
  descending then ID ascending. Match the entire trimmed query against a tag
  (ASCII case-insensitive) OR require every literal query token in current
  text (SQLite FTS5 `unicode61 remove_diacritics 2`, no stemming,
  prefix or operator interpretation).
  Reject tokenless queries and any query containing a normalized token of
  32,768 UTF-8 bytes or more, including for tag searches. FTS5 truncates
  indexed tokens at that boundary, so even an exact-length token could
  match a longer word. This limit applies per token, not to stored text.
  Terms split across tags and text do not qualify.
  Deduplicate by ID. Reject empty queries. Do not search history or metadata.

Commit each mutation and both search updates atomically. Failure leaves the
record and both search views unchanged. Reject malformed JSON, duplicate keys,
wrong types, blank values, invalid tags and unsupported fields or versions
with nonzero exit and a JSON error identifying the problem. Basic clients must
preserve all omitted fields, including nested metadata. If a client cannot
round-trip an enrichment, use a partial update or reject the write explicitly.
Never discard fields, widen scope or substitute a more permissive access rule.

Check access, protection and the current revision inside the write transaction.
Each successful patch increments revision, even for identical values. Merge
disjoint patches; the last committed patch wins on the same field. In a
disposable test force a failure after mutation but before commit and reopen:
verify the original revision, text and both search paths, not just validation.

## Expected correction and restart checks

Use separate invocations in synthetic store A with the example above and an
authorized editor. Start store B empty.

1. After restart, `search Cedar` and `search exports` each return `mem_a17` once.
2. Run `update mem_a17 '{"text":"Project Kite chose Maple for the export format.","tags":["kite","delivery"]}'`.
   Only text, tags, revision (now 2) and `updated_at` (for example
   `2026-01-11T09:00:00Z`) change. Compare the complete `get` result with the
   example. All other values must remain equal, including access and source.
3. Restart. Cedar and exports each yield zero hits. Maple and delivery each
   yield the same ID once. A rejected blank edit leaves those results intact.
4. In B, get, update and remove for A's ID fail as absent. List and both new
   searches count zero. A remains unchanged.
5. In A, an otherwise authorized ordinary editor cannot edit or remove a
   separate protected, unpinned record. It remains searchable after restart.
   Remove the pinned, unprotected `mem_a17`. Restart. Get fails, list omits
   that ID, and neither keyword nor full-text search returns it.

## CLI acceptance script

Run from the checkout with Python 3 and a candidate debug binary. Every call
starts a separate process. The script uses the synthetic example above, reads
decimals exactly and discards both stores when it exits. Expected successful
outputs have a `record` for add, get and update, and an `id` for remove.
Expect JSON errors on stderr and no stdout for failed operations.

```sh
python3 - <<'PY'
import json, subprocess, tempfile
from decimal import Decimal
from pathlib import Path

def call(store, *args, fail=False):
    p = subprocess.run(["target/debug/sencias", "--store", store, "--json", *args],
                       capture_output=True)
    assert (p.returncode != 0) == fail, (args, p.stderr)
    assert not (p.stdout if fail else p.stderr)
    result = json.loads(p.stderr if fail else p.stdout, parse_float=Decimal)
    assert result["ok"] == (not fail)
    if fail:
        return result["error"]
    if args != ("init",):
        assert result["store_id"] == stores[store]
    return result

def hits(store, term, records):
    page = call(store, "memory", "search", term)
    assert page["records"] == records and page["count"] == len(records)
    assert not page["has_more"]

with tempfile.TemporaryDirectory() as tmp:
    a, b = Path(tmp) / "a.db", Path(tmp) / "b.db"
    stores = {s: call(s, "init")["store_id"] for s in (a, b)}
    assert stores[a] != stores[b]
    example = Path("docs/memory-record.md").read_text().split("```json")[1].split("```")[0]
    data = json.loads(example)
    for key in ("id", "revision", "created_at", "updated_at"):
        del data[key]
    record = call(a, "memory", "add", json.dumps(data))["record"]
    mid = record["id"]
    assert record["revision"] == 1
    for term in ("Cedar", "exports"):
        hits(a, term, [record])
    patch = {"text": "Project Kite chose Maple for the export format.",
             "tags": ["kite", "delivery"]}
    saved = call(a, "memory", "update", mid, json.dumps(patch))["record"]
    assert saved == dict(record, **patch, revision=2, updated_at=saved["updated_at"])
    call(a, "memory", "update", mid, '{"text":" "}', fail=True)
    for term in ("Cedar", "exports"):
        hits(a, term, [])
    for term in ("Maple", "delivery"):
        hits(a, term, [saved])
        hits(b, term, [])
    assert call(b, "memory", "list")["count"] == 0
    absent = call(b, "memory", "get", mid, fail=True)
    assert call(b, "memory", "update", mid, '{"tags":[]}', fail=True) == absent
    assert call(b, "memory", "remove", mid, fail=True) == absent
    assert call(a, "memory", "get", mid)["record"] == saved
    data.update(text="Quartz", tags=[], protected=True, recall_pinned=False)
    locked = call(a, "memory", "add", json.dumps(data))["record"]
    call(a, "memory", "update", locked["id"], '{"text":"X"}', fail=True)
    call(a, "memory", "remove", locked["id"], fail=True)
    assert call(a, "memory", "remove", mid)["id"] == mid
    assert call(a, "memory", "get", mid, fail=True) == absent
    assert call(a, "memory", "list")["records"] == [locked]
    hits(a, "Quartz", [locked])
    for term in ("Maple", "delivery"):
        hits(a, term, [])
    print("Verified correction, store isolation, protection and removal", mid)
PY
```
