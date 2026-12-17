use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub username: String,
    pub password: String,
    pub url: String,
    pub notes: String,
    pub created_at: u64,
    pub updated_at: u64,
}

impl Entry {
    pub fn new(
        title: String,
        username: String,
        password: String,
        url: String,
        notes: String,
    ) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        Self {
            id: Uuid::new_v4().to_string(),
            title,
            username,
            password,
            url,
            notes,
            created_at: now,
            updated_at: now,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VaultData {
    pub version: u16,
    pub entries: Vec<Entry>,
}

impl Default for VaultData {
    fn default() -> Self {
        Self {
            version: 1,
            entries: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_new_sets_fields_and_timestamps() {
        let e = Entry::new(
            "GitHub".into(),
            "alice".into(),
            "s3cret".into(),
            "https://github.com".into(),
            "".into(),
        );
        assert_eq!(e.title, "GitHub");
        assert_eq!(e.username, "alice");
        assert_eq!(e.password, "s3cret");
        assert!(e.created_at > 0);
        assert_eq!(e.created_at, e.updated_at);
        assert!(!e.id.is_empty());
    }

    #[test]
    fn vault_data_json_roundtrip_preserves_all_fields() {
        let mut d = VaultData::default();
        d.entries.push(Entry::new(
            "t".into(),
            "u".into(),
            "p".into(),
            "url".into(),
            "note".into(),
        ));
        let json = serde_json::to_string(&d).unwrap();
        let back: VaultData = serde_json::from_str(&json).unwrap();
        assert_eq!(back, d);
        assert_eq!(back.entries[0].password, "p");
    }
}
