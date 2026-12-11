use std::path::{Path, PathBuf};

use serde_json::{Value, json};

pub(crate) fn defaults() -> Value {
    json!({
        "theme": "system", "language": "en", "calendar": "auto", "digits": "auto",
        "density": "comfortable", "readingPane": "right", "conversationView": true,
        "richMailInDark": false, "markRead": "never", "undoSeconds": 0,
        "warnExternal": true, "notifications": false, "notificationPreview": false,
        "agentInstructions": "", "triage": false, "providers": [], "hideSecrets": true,
        // Runtime-owned sync preferences. The UI may override the cadence later.
        "syncPaused": false,
        "syncInboxSeconds": 30,
        "syncBackgroundSeconds": 120,
        "syncAllSeconds": 600,
        "syncFocusDebounceMillis": 500,
        "syncRequestTimeoutSeconds": 120
    })
}

fn path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

/// Load the persisted settings, filling any key a newer build added.
pub(crate) fn load(data_dir: &Path) -> Value {
    let mut settings = defaults();
    let Ok(raw) = std::fs::read(path(data_dir)) else {
        return settings;
    };
    let Ok(Value::Object(saved)) = serde_json::from_slice::<Value>(&raw) else {
        return settings;
    };
    for (key, value) in saved {
        if settings.get(&key).is_some() {
            settings[key] = value;
        }
    }
    settings
}

/// Persist non-secret preferences. Failure to write must not fail the command
/// that changed a setting; the in-memory value is still authoritative.
pub(crate) fn save(data_dir: &Path, settings: &Value) {
    let Ok(raw) = serde_json::to_vec_pretty(settings) else {
        return;
    };
    let destination = path(data_dir);
    let temporary = destination.with_extension("json.tmp");
    if std::fs::write(&temporary, raw).is_ok() {
        let _ = std::fs::rename(&temporary, &destination);
    }
}

pub(crate) fn apply(settings: &mut Value, patch: Value) -> Result<(), String> {
    let fields = patch
        .as_object()
        .ok_or("Settings patch must be an object")?;
    let mut next = settings.clone();
    for (field, value) in fields {
        if matches!(
            field.as_str(),
            "syncInboxSeconds"
                | "syncBackgroundSeconds"
                | "syncAllSeconds"
                | "syncRequestTimeoutSeconds"
                | "syncFocusDebounceMillis"
        ) {
            let value = value.as_u64().ok_or("Invalid setting value")?;
            let (min, max) = match field.as_str() {
                "syncFocusDebounceMillis" => (0, 5_000),
                _ => (5, 3_600),
            };
            if !(min..=max).contains(&value) {
                return Err("Invalid setting value".into());
            }
            next[field.as_str()] = json!(value);
            continue;
        }
        if matches!(
            field.as_str(),
            "syncPaused" | "notifications" | "notificationPreview" | "hideSecrets"
        ) {
            if !value.is_boolean() {
                return Err("Invalid setting value".into());
            }
            next[field.as_str()] = value.clone();
            continue;
        }
        let allowed: &[&str] = match field.as_str() {
            "theme" => &["system", "light", "dark"],
            "language" => &["en", "fa"],
            "calendar" => &["auto", "jalali", "gregorian"],
            "digits" => &["auto", "persian", "latin"],
            "density" => &["comfortable", "compact"],
            "readingPane" => &["right", "bottom", "off"],
            _ => return Err("This setting is not supported by the native preview".into()),
        };
        if !value.as_str().is_some_and(|value| allowed.contains(&value)) {
            return Err("Invalid setting value".into());
        }
        next[field] = value.clone();
    }
    *settings = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_patch_does_not_change_settings() {
        let mut settings = defaults();
        assert!(apply(&mut settings, json!({"language":"fa","theme":"invalid"})).is_err());
        assert_eq!(settings, defaults());
        apply(&mut settings, json!({"language":"fa","theme":"dark"})).unwrap();
        assert_eq!(settings["language"], "fa");
        assert_eq!(settings["theme"], "dark");
    }

    #[test]
    fn sync_pause_is_a_boolean_and_survives_a_reload() {
        let directory = tempfile::tempdir().unwrap();
        let mut settings = load(directory.path());
        assert_eq!(settings["syncPaused"], false);
        apply(&mut settings, json!({"syncPaused": true})).unwrap();
        save(directory.path(), &settings);
        assert_eq!(load(directory.path())["syncPaused"], true);
        assert!(apply(&mut settings, json!({"syncPaused": "yes"})).is_err());
    }
}
