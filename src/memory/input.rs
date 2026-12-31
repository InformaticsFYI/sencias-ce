use super::Result;
use serde::Deserializer;
use serde::de::{Error, MapAccess, Visitor};
use serde_json::{Map, Value, json, value::RawValue};
use std::collections::HashSet;
use std::fmt;

// Inspect object keys before serde_json can collapse duplicates. Decode scalars
// separately so arbitrary-precision numbers never pass through a float.
struct Object(usize);

impl<'de> Visitor<'de> for Object {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON object")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> std::result::Result<Value, M::Error> {
        let mut fields = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if fields.contains_key(&key) {
                return Err(M::Error::custom(format!("duplicate key {key:?}")));
            }
            // These names have special meaning when serializing serde_json values.
            if key.starts_with("$serde_json::private::") {
                return Err(M::Error::custom("reserved JSON key"));
            }
            let raw = map.next_value::<&RawValue>()?;
            fields.insert(key, decode(raw, self.0).map_err(M::Error::custom)?);
        }
        Ok(Value::Object(fields))
    }
}

fn decode(raw: &RawValue, remaining: usize) -> Result<Value> {
    if remaining == 0 {
        return Err("JSON nesting too deep".into());
    }
    let text = raw.get();
    match text.as_bytes()[0] {
        b'{' => {
            Ok(serde_json::Deserializer::from_str(text).deserialize_map(Object(remaining - 1))?)
        }
        b'[' => {
            let items: Vec<&RawValue> = serde_json::from_str(text)?;
            let values = items
                .into_iter()
                .map(|v| decode(v, remaining - 1))
                .collect::<Result<Vec<_>>>()?;
            Ok(Value::Array(values))
        }
        _ => Ok(serde_json::from_str(text)?),
    }
}

pub(crate) fn parse(text: &str, max_depth: usize) -> Result<Value> {
    let raw = serde_json::from_str::<&RawValue>(text)?;
    decode(raw, max_depth + 1)
}

pub(crate) fn only(value: &Value, allowed: &[&str]) -> Result<()> {
    let fields = value.as_object().ok_or("expected a JSON object")?;
    for key in fields.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("unsupported field {key:?}").into());
        }
    }
    Ok(())
}

fn required(value: &Value, key: &str) -> Result<()> {
    if value[key].as_str().is_none_or(|s| s.trim().is_empty()) {
        return Err(format!("expected nonblank string for {key}").into());
    }
    Ok(())
}

fn editable(value: &Value) -> Result<()> {
    if value.get("text").is_some() {
        required(value, "text")?;
    }
    if let Some(tags) = value.get("tags") {
        let mut seen = HashSet::new();
        for tag in tags.as_array().ok_or("expected tags array")? {
            let tag = tag.as_str().ok_or("expected string tag")?.trim();
            if tag.is_empty() || !seen.insert(tag.to_ascii_lowercase()) {
                return Err("expected unique nonblank tags".into());
            }
        }
    }
    Ok(())
}

pub(super) fn apply(record: &mut Value, text: &str) -> Result<()> {
    let value = parse(text, 100)?;
    only(&value, &["text", "tags"])?;
    if value.get("text").is_none() && value.get("tags").is_none() {
        return Err("expected text and/or tags".into());
    }
    editable(&value)?;
    if let Value::Object(patch) = value {
        record.as_object_mut().unwrap().extend(patch);
    }
    Ok(())
}

pub(super) fn record(text: &str) -> Result<Value> {
    let mut value = parse(text, 100)?;
    only(
        &value,
        &[
            "version",
            "type",
            "text",
            "source",
            "tags",
            "scope",
            "access",
            "relationships",
            "protected",
            "recall_pinned",
            "d_score",
            "salience",
            "actionable",
            "metadata",
        ],
    )?;
    let fields = value.as_object_mut().unwrap();
    fields.entry("version").or_insert(json!(1));
    fields.entry("tags").or_insert(json!([]));
    for flag in ["protected", "recall_pinned", "actionable"] {
        fields.entry(flag).or_insert(json!(false));
    }
    validate(&value)?;
    Ok(value)
}

fn validate(value: &Value) -> Result<()> {
    if value["version"].as_u64() != Some(1) {
        return Err("expected memory version 1".into());
    }
    if let Some(access) = value.get("access")
        && access != &json!({"read": ["owner"], "write": ["owner"]})
    {
        return Err("only owner read/write access is supported".into());
    }
    required(value, "type")?;
    required(value, "text")?;
    editable(value)?;
    let source = &value["source"];
    if !source.is_object() {
        return Err("expected source object".into());
    }
    only(source, &["kind", "ref", "author"])?;
    required(source, "kind")?;
    required(source, "ref")?;
    if source.get("author").is_some() {
        required(source, "author")?;
    }
    if let Some(scope) = value.get("scope") {
        only(scope, &["project", "principal"])?;
        for key in scope.as_object().unwrap().keys() {
            required(scope, key)?;
        }
    }
    if let Some(links) = value.get("relationships") {
        for link in links.as_array().ok_or("expected relationships array")? {
            only(link, &["kind", "id"])?;
            required(link, "kind")?;
            required(link, "id")?;
        }
    }
    for flag in ["protected", "recall_pinned", "actionable"] {
        if !value[flag].is_boolean() {
            return Err(format!("expected boolean {flag}").into());
        }
    }
    for score in ["d_score", "salience"] {
        if let Some(number) = value.get(score)
            && !number.as_f64().is_some_and(f64::is_finite)
        {
            return Err(format!("expected finite {score}").into());
        }
    }
    if let Some(metadata) = value.get("metadata")
        && !metadata.is_object()
    {
        return Err("expected metadata object".into());
    }
    Ok(())
}
