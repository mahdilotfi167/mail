use crate::SecretError;

/// The address of one secret.
///
/// `service` groups related credentials (for example `ews`, `graph`, or
/// `llm/openrouter`), while `name` identifies one entry inside that group. The
/// OS keychain backend prefixes both with the application service name, so two
/// apps cannot collide.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SecretKey {
    service: String,
    name: String,
}

impl SecretKey {
    /// Creates a key.
    ///
    /// Values are validated by the store on first use, so `new` itself does not
    /// allocate an error path.
    pub fn new(service: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            service: service.into(),
            name: name.into(),
        }
    }

    /// The service or namespace that groups this secret.
    pub fn service(&self) -> &str {
        &self.service
    }

    /// The name of this secret inside its service.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn validate(&self) -> Result<(), SecretError> {
        if self.service.trim().is_empty() {
            return Err(SecretError::InvalidKey(
                "service must not be empty".to_owned(),
            ));
        }
        if self.name.trim().is_empty() {
            return Err(SecretError::InvalidKey("name must not be empty".to_owned()));
        }
        if self.service.contains('\0') || self.name.contains('\0') {
            return Err(SecretError::InvalidKey(
                "keys must not contain NUL".to_owned(),
            ));
        }
        if self.service.chars().any(char::is_control) || self.name.chars().any(char::is_control) {
            return Err(SecretError::InvalidKey(
                "keys must not contain control characters".to_owned(),
            ));
        }
        let total = self.service.len().saturating_add(self.name.len());
        if total > 1024 {
            return Err(SecretError::InvalidKey(
                "key is longer than 1024 bytes".to_owned(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_its_parts() {
        let key = SecretKey::new("ews", "account-1/password");
        assert_eq!(key.service(), "ews");
        assert_eq!(key.name(), "account-1/password");
    }

    #[test]
    fn rejects_bad_keys() {
        assert!(SecretKey::new("", "x").validate().is_err());
        assert!(SecretKey::new("ews", "  ").validate().is_err());
        assert!(SecretKey::new("ews\0", "x").validate().is_err());
        assert!(SecretKey::new("ews", "x\n").validate().is_err());
        assert!(SecretKey::new("a".repeat(1024), "b").validate().is_err());
    }

    #[test]
    fn accepts_persian_names() {
        let key = SecretKey::new("ews", "حساب-۱/گذرواژه");
        assert!(key.validate().is_ok());
    }
}
