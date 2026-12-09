//! Small JSON Schema checks for tool arguments.
//!
//! Mail tool schemas use a deliberately small subset of JSON Schema. This
//! validator covers that subset and returns a corrective message the model
//! can act on. It is not a general-purpose schema engine.

use serde_json::Value;

/// Validate `args` against `schema`.
pub fn validate_arguments(schema: &Value, args: &Value) -> Result<(), String> {
    match schema {
        Value::Bool(true) => Ok(()),
        Value::Bool(false) => Err("no arguments are accepted".into()),
        Value::Object(object) => validate_object(object, args),
        _ => Err("the tool schema is invalid".into()),
    }
}

fn validate_object(schema: &serde_json::Map<String, Value>, value: &Value) -> Result<(), String> {
    if let Some(Value::String(expected)) = schema.get("type")
        && !matches_type(expected, value)
    {
        return Err(format!("expected {expected}"));
    }

    if let Some(Value::Array(values)) = schema.get("enum")
        && !values.iter().any(|candidate| candidate == value)
    {
        return Err(format!(
            "expected one of {}",
            values
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    if let Some(Value::Array(variants)) = schema.get("oneOf") {
        let matches = variants
            .iter()
            .filter(|variant| validate_arguments(variant, value).is_ok())
            .count();
        if matches != 1 {
            return Err("expected exactly one schema variant to match".into());
        }
    }
    if let Some(Value::Array(variants)) = schema.get("anyOf")
        && !variants
            .iter()
            .any(|variant| validate_arguments(variant, value).is_ok())
    {
        return Err("expected at least one schema variant to match".into());
    }
    if let Some(Value::Array(variants)) = schema.get("allOf") {
        for variant in variants {
            validate_arguments(variant, value)?;
        }
    }

    if let Some(Value::Object(properties)) = schema.get("properties") {
        if let Value::Object(map) = value {
            if let Some(Value::Array(required)) = schema.get("required") {
                for name in required.iter().filter_map(Value::as_str) {
                    if !map.contains_key(name) {
                        return Err(format!("missing required argument `{name}`"));
                    }
                }
            }
            for (name, property_schema) in properties {
                if let Some(property_value) = map.get(name) {
                    validate_arguments(property_schema, property_value)
                        .map_err(|error| format!("argument `{name}`: {error}"))?;
                }
            }
            if schema.get("additionalProperties") == Some(&Value::Bool(false)) {
                for name in map.keys() {
                    if !properties.contains_key(name) {
                        return Err(format!("unexpected argument `{name}`"));
                    }
                }
            }
            Ok(())
        } else if schema.get("type") == Some(&Value::String("object".into())) {
            Err("expected object".into())
        } else {
            Ok(())
        }
    } else if schema.get("type") == Some(&Value::String("object".into())) {
        if value.is_object() {
            Ok(())
        } else {
            Err("expected object".into())
        }
    } else if schema.get("type") == Some(&Value::String("array".into())) {
        validate_array(schema, value)
    } else {
        Ok(())
    }
}

fn validate_array(schema: &serde_json::Map<String, Value>, value: &Value) -> Result<(), String> {
    let Value::Array(items) = value else {
        return Err("expected array".into());
    };
    if let Some(Value::Number(min)) = schema.get("minItems")
        && let Some(min) = min.as_u64()
        && (items.len() as u64) < min
    {
        return Err(format!("expected at least {min} items"));
    }
    if let Some(Value::Number(max)) = schema.get("maxItems")
        && let Some(max) = max.as_u64()
        && (items.len() as u64) > max
    {
        return Err(format!("expected at most {max} items"));
    }
    if let Some(item_schema) = schema.get("items") {
        for (index, item) in items.iter().enumerate() {
            validate_arguments(item_schema, item)
                .map_err(|error| format!("item {index}: {error}"))?;
        }
    }
    Ok(())
}

fn matches_type(expected: &str, value: &Value) -> bool {
    match expected {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
        "number" => value.is_number(),
        "null" => value.is_null(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn required_and_unexpected_arguments() {
        let schema = json!({
            "type": "object",
            "properties": {
                "query": { "type": "string" },
                "limit": { "type": "integer" }
            },
            "required": ["query"],
            "additionalProperties": false
        });
        assert!(validate_arguments(&schema, &json!({"query": "hello"})).is_ok());
        assert!(validate_arguments(&schema, &json!({})).is_err());
        assert!(validate_arguments(&schema, &json!({"query": 1})).is_err());
        assert!(validate_arguments(&schema, &json!({"query": "x", "nope": true})).is_err());
    }

    #[test]
    fn arrays_and_enums() {
        let schema = json!({
            "type": "array",
            "maxItems": 2,
            "items": { "type": "string", "enum": ["inbox", "sent"] }
        });
        assert!(validate_arguments(&schema, &json!(["inbox"])).is_ok());
        assert!(validate_arguments(&schema, &json!(["drafts"])).is_err());
        assert!(validate_arguments(&schema, &json!(["inbox", "sent", "x"])).is_err());
    }
}
