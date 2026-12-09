use std::collections::HashMap;
use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::{SecretError, SecretKey, SecretStore, SecretValue};

/// A process-local secret store for tests and explicit non-persistent fallback.
///
/// This store does not touch the OS keychain, does not encrypt at rest (there is
/// no rest), and loses everything when the process exits. Use it in tests and in
/// code paths where the caller has deliberately chosen an ephemeral store.
#[derive(Debug, Default)]
pub struct MemoryStore {
    entries: RwLock<HashMap<SecretKey, SecretValue>>,
}

impl MemoryStore {
    /// Creates an empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a store from existing entries. Later duplicates replace earlier
    /// ones.
    pub fn with_entries(entries: impl IntoIterator<Item = (SecretKey, SecretValue)>) -> Self {
        let entries = entries.into_iter().collect();
        Self {
            entries: RwLock::new(entries),
        }
    }

    /// The number of stored secrets. Returns `0` if the lock was poisoned.
    pub fn len(&self) -> usize {
        self.read().map(|guard| guard.len()).unwrap_or(0)
    }

    /// Whether the store is empty. Returns `true` if the lock was poisoned.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Removes every secret.
    pub fn clear(&self) -> Result<(), SecretError> {
        self.write()?.clear();
        Ok(())
    }

    fn read(&self) -> Result<RwLockReadGuard<'_, HashMap<SecretKey, SecretValue>>, SecretError> {
        self.entries
            .read()
            .map_err(|_| SecretError::backend("in-memory secret store lock is poisoned"))
    }

    fn write(&self) -> Result<RwLockWriteGuard<'_, HashMap<SecretKey, SecretValue>>, SecretError> {
        self.entries
            .write()
            .map_err(|_| SecretError::backend("in-memory secret store lock is poisoned"))
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, key: &SecretKey) -> Result<Option<SecretValue>, SecretError> {
        key.validate()?;
        Ok(self.read()?.get(key).cloned())
    }

    fn set(&self, key: &SecretKey, value: &SecretValue) -> Result<(), SecretError> {
        key.validate()?;
        self.write()?.insert(key.clone(), value.clone());
        Ok(())
    }

    fn delete(&self, key: &SecretKey) -> Result<(), SecretError> {
        key.validate()?;
        self.write()?.remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::SecretStoreExt;

    #[test]
    fn round_trips_a_secret() {
        let store = MemoryStore::new();
        let key = SecretKey::new("ews", "account-1/password");
        assert!(store.get(&key).unwrap().is_none());

        store.set_str(&key, "hunter2").unwrap();
        assert_eq!(store.get_str(&key).unwrap().unwrap().as_str(), "hunter2");
        assert_eq!(store.len(), 1);

        store.delete(&key).unwrap();
        assert!(store.get(&key).unwrap().is_none());
        assert!(store.is_empty());
    }

    #[test]
    fn delete_is_idempotent() {
        let store = MemoryStore::new();
        let key = SecretKey::new("llm", "openrouter");
        store.delete(&key).unwrap();
        store.delete(&key).unwrap();
    }

    #[test]
    fn overwrites_in_place() {
        let store = MemoryStore::new();
        let key = SecretKey::new("llm", "openrouter");
        store.set_str(&key, "first").unwrap();
        store.set_str(&key, "second").unwrap();
        assert_eq!(store.get_str(&key).unwrap().unwrap().as_str(), "second");
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn separates_services_and_names() {
        let store = MemoryStore::new();
        let ews = SecretKey::new("ews", "password");
        let graph = SecretKey::new("graph", "password");
        let other = SecretKey::new("ews", "token");
        store.set_str(&ews, "a").unwrap();
        store.set_str(&graph, "b").unwrap();
        store.set_str(&other, "c").unwrap();
        assert_eq!(store.get_str(&ews).unwrap().unwrap().as_str(), "a");
        assert_eq!(store.get_str(&graph).unwrap().unwrap().as_str(), "b");
        assert_eq!(store.get_str(&other).unwrap().unwrap().as_str(), "c");
    }

    #[test]
    fn binary_secrets_round_trip() {
        let store = MemoryStore::new();
        let key = SecretKey::new("db", "sqlcipher-key");
        store
            .set(&key, &SecretValue::from_bytes(vec![0, 1, 2, 255]))
            .unwrap();
        assert_eq!(
            store.get(&key).unwrap().unwrap().expose_secret(),
            &[0, 1, 2, 255]
        );
    }

    #[test]
    fn is_object_safe_and_shareable() {
        let store: Arc<dyn SecretStore> = Arc::new(MemoryStore::new());
        let key = SecretKey::new("ews", "shared");
        store.set_str(&key, "value").unwrap();
        assert_eq!(store.get_str(&key).unwrap().unwrap().as_str(), "value");
    }

    #[test]
    fn survives_concurrent_access() {
        let store = Arc::new(MemoryStore::new());
        let mut handles = Vec::new();
        for index in 0..8 {
            let store = Arc::clone(&store);
            handles.push(std::thread::spawn(move || {
                let key = SecretKey::new("concurrent", format!("key-{index}"));
                store.set_str(&key, &format!("value-{index}")).unwrap();
                let expected = format!("value-{index}");
                assert_eq!(
                    store.get_str(&key).unwrap().unwrap().as_str(),
                    expected.as_str()
                );
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(store.len(), 8);
    }

    #[test]
    fn rejects_invalid_keys() {
        let store = MemoryStore::new();
        assert!(store.get(&SecretKey::new("", "x")).is_err());
        assert!(store.set_str(&SecretKey::new("ews", ""), "x").is_err());
    }

    #[test]
    fn seeds_and_clears_entries() {
        let key = SecretKey::new("ews", "seeded");
        let store = MemoryStore::with_entries([(key.clone(), SecretValue::from("value"))]);
        assert_eq!(store.get_str(&key).unwrap().unwrap().as_str(), "value");
        store.clear().unwrap();
        assert!(store.is_empty());
    }

    #[test]
    fn get_str_rejects_non_utf8() {
        let store = MemoryStore::new();
        let key = SecretKey::new("ews", "binary");
        store
            .set(&key, &SecretValue::from_bytes(vec![0xff, 0xfe]))
            .unwrap();
        assert!(matches!(store.get_str(&key), Err(SecretError::Backend(_))));
    }
}
