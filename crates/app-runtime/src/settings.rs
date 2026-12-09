use serde_json::{Value, json};

pub(crate) fn defaults() -> Value {
    json!({
        "theme": "system", "language": "en", "calendar": "auto", "digits": "auto",
        "density": "comfortable", "readingPane": "right", "conversationView": true,
        "richMailInDark": false, "markRead": "never", "undoSeconds": 0,
        "warnExternal": true, "notifications": false, "notificationPreview": false,
        "agentInstructions": "", "triage": false, "aiMode": "local", "providers": []
    })
}

pub(crate) fn apply(settings: &mut Value, patch: Value) -> Result<(), String> {
    let fields = patch
        .as_object()
        .ok_or("Settings patch must be an object")?;
    let mut next = settings.clone();
    for (field, value) in fields {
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
}
