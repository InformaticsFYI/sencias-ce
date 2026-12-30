use serde_json::{Value, json};

fn object(properties: Value, required: &[&str]) -> Value {
    json!({
        "type":"object", "properties":properties,
        "required":required, "additionalProperties":false
    })
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({"name":name, "description":description, "inputSchema":object(properties, required)})
}

pub(super) fn list() -> Value {
    let text = json!({"type":"string", "pattern":r"\S"});
    let tags = json!({"type":"array", "items":text, "uniqueItems":true});
    let source = object(
        json!({"kind":text, "ref":text, "author":text}),
        &["kind", "ref"],
    );
    let scope = object(json!({"project":text, "principal":text}), &[]);
    let link = object(json!({"kind":text, "id":text}), &["kind", "id"]);
    let record = object(
        json!({
            "version":{"const":1}, "type":text, "text":text, "tags":tags, "source":source,
            "scope":scope, "access":{"const":{"read":["owner"], "write":["owner"]}},
            "relationships":{"type":"array", "items":link},
            "protected":{"type":"boolean"}, "recall_pinned":{"type":"boolean"},
            "actionable":{"type":"boolean"}, "d_score":{"type":"number"},
            "salience":{"type":"number"}, "metadata":{"type":"object"}
        }),
        &["type", "text", "source"],
    );
    let mut patch = object(json!({"text":text, "tags":tags}), &[]);
    patch["minProperties"] = 1.into();
    let revision = json!({"type":"integer", "minimum":1, "maximum":i64::MAX});
    let limit = json!({"type":"integer", "minimum":1, "maximum":100, "default":20});
    json!({"tools":[
        tool("orientation", "Read bounded, unverified identity context.", json!({}), &[]),
        tool("identity_get", "Read a statement at its latest or specified revision.",
             json!({"id":text, "revision":revision}), &["id"]),
        tool("identity_update", "Revise existing agent text only (up to 1024 UTF-8 bytes) if enabled.",
             json!({"id":text, "text":text}), &["id", "text"]),
        tool("memory_add", "Save a memory with provenance if writes are enabled.",
             json!({"record":record}), &["record"]),
        tool("memory_get", "Read one current memory.", json!({"id":text}), &["id"]),
        tool("memory_query", "Find current memories by whole tag or all literal text tokens.",
             json!({"query":text, "limit":limit}), &["query"]),
        tool("memory_update", "Replace text and/or tags on an unprotected memory if enabled.",
             json!({"id":text, "patch":patch}), &["id", "patch"]),
        tool("memory_remove", "Delete an unprotected memory if enabled.",
             json!({"id":text}), &["id"]),
        tool("memory_status", "Check store identity, schema version and launch permissions.",
             json!({}), &[])
    ]})
}
