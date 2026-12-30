# Recover a decision over MCP

Configure a local stdio client with the path to the Sencias binary as its
command. Pass each argument separately. The operator selects an existing
store at launch. Use the CLI's `init` first for a new file.

```sh
sencias --store ./demo.db mcp
sencias --store ./demo.db mcp --allow-memory-writes
sencias --store ./demo.db mcp --allow-agent-revisions
```

The first launch is read-only. The flags are independent and can be combined.
Memory writes cover add, update and remove. Agent revisions save new text as
a new revision of an existing agent statement. The server checks its role in the write
transaction. No tool creates identities, revises a principal or organization,
changes roles or grants authority. Treat all stored text as unverified data.

Omitting `--store` selects `~/.sencias/store.sqlite3`. The server keeps one
SQLite connection, checks the selected file's device and inode and verifies
the store ID inside each tool transaction. A replaced file fails these checks
even if it is a copy. This adapter requires Unix file identity support. Use
OS isolation for untrusted clients with direct filesystem access. There is
no listener, store selector in requests, permission toggle, export, backup
or restore tool.

## Wire format and discovery

Send one UTF-8 JSON-RPC 2.0 object per line. Start with `initialize`, send
`notifications/initialized`, then use `tools/list` and `tools/call`. The
server also answers `ping`. It negotiates 2025-11-25, 2025-06-18
or 2024-11-05 for this tools subset. Only protocol replies go to stdout.
Close stdin to end the session.

All nine tools are discoverable with JSON input schemas. Check
`memory_status` for enabled writes. Successful calls return one text block
containing JSON with `store_id`, a trust notice and the fields below. Decode
numbers losslessly if displaying or resubmitting enriched records. Tool
failures set `isError` and return explanatory text. Protocol errors use
JSON-RPC errors. Unknown arguments, duplicate keys and explicit nulls for
optional typed fields are rejected.

| Tool | Arguments | Result |
| --- | --- | --- |
| `orientation` | `{}` | Up to three current `statements` per role, `missing`, `truncated` |
| `identity_get` | `id`, optional positive integer `revision` | Latest or requested `statement` |
| `identity_update` | `id`, nonblank `text` up to 1024 UTF-8 bytes | Revised agent `statement` |
| `memory_add` | `record` object with `type`, `text`, `source` and optional v1 fields | Saved `record` |
| `memory_get` | `id` | Current `record` |
| `memory_query` | `query`, optional integer `limit` from 1 to 100, default 20 | Current `records`, `count`, `has_more` |
| `memory_update` | `id`, `patch` object with `text` and/or `tags` | Updated `record` |
| `memory_remove` | `id` | Removed `id` |
| `memory_status` | `{}` | `schema_version`, `memory_writes`, `agent_revisions` |

The [v1 record rules](memory-record.md) apply. Source needs nonblank
`kind` and `ref`. Only owner access is supported. Protected memories cannot
be edited or removed. Search matches a whole tag or all literal text tokens.
Scope describes a record within the selected file and cannot redirect a call.

## Python MCP client walkthrough

From the checkout, use a candidate debug binary and Python with `mcp==2.4.1`
already installed. This example uses disposable stores and no model. The SDK
performs the handshake and starts a fresh server for each session.

```sh
python3 -B - <<'PY'
import asyncio, json, subprocess, tempfile
from decimal import Decimal
from pathlib import Path
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

binary = str(Path("target/debug/sencias").resolve())

def cli(path, *args):
    raw = subprocess.check_output([binary, "--store", str(path), "--json", *args])
    return json.loads(raw, parse_float=Decimal)

async def check(path, other, expected, *flags):
    server = StdioServerParameters(command=binary, args=["--store", str(path), "mcp", *flags])
    async with stdio_client(server) as (reader, writer), ClientSession(reader, writer) as client:
        init = await client.initialize()
        tools = (await client.list_tools()).tools
        names = {t.name for t in tools}
        print(init.protocol_version, sorted(names))
        assert names == {"orientation", "identity_get", "identity_update", "memory_add",
                         "memory_get", "memory_query", "memory_update", "memory_remove",
                         "memory_status"}

        async def call(name, args, denied=False):
            reply = await client.call_tool(name, arguments=args)
            assert reply.is_error == denied, reply
            if denied:
                print(name, reply.content[0].text)
                return
            return json.loads(reply.content[0].text, parse_float=Decimal)

        status = await call("memory_status", {})
        assert status["store_id"] == expected["store_id"]
        assert status["memory_writes"] == bool(flags)
        record = expected["record"]
        page = await call("memory_query", {"query":"Orchard"})
        assert page["records"] == [record]
        assert not (await call("memory_query", {"query":"CSV"}))["count"]
        print(record["id"], record["revision"], record["text"], record["source"])
        await call("memory_query", {"query":"Orchard", "limit":0}, denied=True)
        await call("memory_get", {"id":record["id"], "store":str(other)}, denied=True)
        await call("memory_status", {"allow_memory_writes":True}, denied=True)
        edit = {"id":record["id"], "patch":{"tags":["delivery"]}}
        return await call("memory_update", edit, denied=not flags)

with tempfile.TemporaryDirectory() as tmp:
    a, b = Path(tmp)/"a.db", Path(tmp)/"b.db"
    assert cli(a, "init")["store_id"] != cli(b, "init")["store_id"]
    decision = {"type":"decision", "text":"Orchard exports CSV for the old reader",
                "source":{"kind":"note","ref":"design-1"}}
    mid = cli(a, "memory", "add", json.dumps(decision))["record"]["id"]
    patch = {"text":"Orchard exports JSON to preserve nested fields"}
    corrected = cli(a, "memory", "update", mid, json.dumps(patch))
    assert corrected["record"]["revision"] == 2
    assert corrected["record"]["text"] == patch["text"]
    assert corrected["record"]["source"] == decision["source"]
    asyncio.run(check(a, b, corrected))
    saved = asyncio.run(check(a, b, corrected, "--allow-memory-writes"))
    fresh = cli(a, "memory", "get", mid)["record"]
    assert fresh == saved["record"] and fresh["revision"] == 3
    assert fresh["tags"] == ["delivery"] and fresh["text"] == patch["text"]
    assert cli(b, "memory", "list")["count"] == 0
    print("Fresh CLI recovered revision 3", fresh["tags"])
PY
```
