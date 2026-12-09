//! Platform-neutral application runtime and account boundaries.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct AccountId(String);

impl AccountId {
    /// Validate an opaque account identifier before using it as a path segment.
    pub fn parse(value: &str) -> Option<Self> {
        if value.is_empty()
            || value.len() > 64
            || !value.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
            })
        {
            return None;
        }
        Some(Self(value.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A registry of non-secret account metadata, owned by the application runtime.
pub struct Runtime<Account> {
    data_dir: PathBuf,
    accounts: BTreeMap<AccountId, Account>,
}

impl<Account> Runtime<Account> {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            accounts: BTreeMap::new(),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn account_dir(&self, id: &AccountId) -> PathBuf {
        self.data_dir
            .join("accounts")
            .join(format!("acct-{}", id.as_str()))
    }

    pub fn register(&mut self, id: AccountId, account: Account) -> Option<Account> {
        self.accounts.insert(id, account)
    }

    pub fn account(&self, id: &AccountId) -> Option<&Account> {
        self.accounts.get(id)
    }

    pub fn accounts(&self) -> impl Iterator<Item = (&AccountId, &Account)> {
        self.accounts.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_directory_is_scoped() {
        let account = AccountId::parse("team-1").unwrap();
        let mut runtime = Runtime::new("state");
        runtime.register(account.clone(), "Team mailbox");
        assert_eq!(runtime.account(&account), Some(&"Team mailbox"));
        assert_eq!(
            runtime.account_dir(&account),
            Path::new("state/accounts/acct-team-1")
        );
        for value in ["", "..", "../team", "/absolute", "a\\b", "C:parent", "Team"] {
            assert!(AccountId::parse(value).is_none());
        }
    }
}
