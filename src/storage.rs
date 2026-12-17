use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

use crate::crypto::{
    create_file, open_file, rekey_file, save_file, KdfParams, VaultError, KEY_LEN,
};
use crate::models::VaultData;

fn rename_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to)
}

pub struct SessionData {
    pub params: KdfParams,
    pub key: Zeroizing<[u8; KEY_LEN]>,
    pub data: VaultData,
}

pub struct VaultStore {
    pub path: PathBuf,
}

impl VaultStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn default_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_default()
            .join("vault")
            .join("vault.vlt")
    }

    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    fn write_atomic(&self, bytes: &[u8]) -> Result<(), VaultError> {
        self.write_atomic_with(bytes, rename_replace)
    }

    fn write_atomic_with(
        &self,
        bytes: &[u8],
        rename: fn(&Path, &Path) -> std::io::Result<()>,
    ) -> Result<(), VaultError> {
        Self::ensure_parent(&self.path)?;
        let tmp = self.path.with_extension("vlt.tmp");
        std::fs::write(&tmp, bytes)?;
        rename(&tmp, &self.path)?;
        Ok(())
    }

    fn ensure_parent(path: &Path) -> Result<(), VaultError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(())
    }

    pub fn create(&self, master: &str) -> Result<(), VaultError> {
        if self.exists() {
            return Err(VaultError::AlreadyExists);
        }
        let params = KdfParams::recommended();
        let bytes = create_file(master, &params, &VaultData::default())?;
        self.write_atomic(&bytes)
    }

    pub fn open(&self, master: &str) -> Result<SessionData, VaultError> {
        let bytes = std::fs::read(&self.path)?;
        let (params, key, data) = open_file(master, &bytes)?;
        Ok(SessionData {
            params,
            key,
            data,
        })
    }

    pub fn save(&self, session: &SessionData) -> Result<(), VaultError> {
        let bytes = save_file(&session.key, &session.params, &session.data)?;
        self.write_atomic(&bytes)
    }

    pub fn change_master(
        &self,
        session: &mut SessionData,
        old_master: &str,
        new_master: &str,
    ) -> Result<(), VaultError> {
        self.open(old_master)?;
        let new_params = KdfParams::recommended();
        let bytes = rekey_file(&session.data, new_master, &new_params)?;
        self.write_atomic(&bytes)?;

        let updated = self.open(new_master)?;
        session.params = updated.params;
        session.key = updated.key;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Entry;

    fn store() -> (tempfile::TempDir, VaultStore) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.vlt");
        (dir, VaultStore::new(path))
    }

    #[test]
    fn create_then_open_roundtrips() {
        let (_d, s) = store();
        assert!(!s.exists());
        s.create("master").unwrap();
        assert!(s.exists());
        let session = s.open("master").unwrap();
        assert!(session.data.entries.is_empty());
    }

    #[test]
    fn create_refuses_to_overwrite() {
        let (_d, s) = store();
        s.create("master").unwrap();
        assert!(matches!(s.create("other"), Err(VaultError::AlreadyExists)));
        assert!(s.open("master").is_ok());
    }

    #[test]
    fn save_persists_changes() {
        let (_d, s) = store();
        s.create("master").unwrap();
        let mut session = s.open("master").unwrap();
        session.data.entries.push(Entry::new(
            "t".into(),
            "u".into(),
            "p".into(),
            "".into(),
            "".into(),
        ));
        s.save(&session).unwrap();
        assert_eq!(s.open("master").unwrap().data.entries.len(), 1);
    }

    #[test]
    fn change_master_replaces_key() {
        let (_d, s) = store();
        s.create("old").unwrap();
        let mut session = s.open("old").unwrap();
        s.change_master(&mut session, "old", "new").unwrap();
        assert!(s.open("new").is_ok());
        assert!(s.open("old").is_err());
    }

    #[test]
    fn failed_rename_does_not_delete_existing_vault() {
        let (_d, s) = store();
        s.create("master").unwrap();
        let before = std::fs::read(&s.path).unwrap();
        let mut session = s.open("master").unwrap();
        session.data.entries.push(Entry::new(
            "t".into(),
            "u".into(),
            "p".into(),
            "".into(),
            "".into(),
        ));
        let bytes =
            crate::crypto::save_file(&session.key, &session.params, &session.data).unwrap();
        let result = s.write_atomic_with(&bytes, |_from, _to| {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "simulated rename failure",
            ))
        });
        assert!(result.is_err());
        assert_eq!(std::fs::read(&s.path).unwrap(), before);
    }
}
