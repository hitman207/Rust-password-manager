use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    XChaCha20Poly1305, XNonce,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::io;
use zeroize::Zeroizing;

use crate::models::VaultData;

pub const MAGIC: [u8; 4] = [b'V', b'L', b'T', b'1'];
pub const VERSION: u16 = 1;
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 24;
pub const KEY_LEN: usize = 32;
pub const HEADER_LEN: usize = 4 + 2 + 4 + 4 + 4 + SALT_LEN;
pub const TAG_LEN: usize = 16;
const MAX_M_COST: u32 = 1_048_576; // 1 GiB
const MAX_T_COST: u32 = 10;
const MAX_P_COST: u32 = 16;

fn validate_params(params: &KdfParams) -> Result<(), VaultError> {
    if params.m_cost == 0
        || params.t_cost == 0
        || params.p_cost == 0
        || params.m_cost > MAX_M_COST
        || params.t_cost > MAX_T_COST
        || params.p_cost > MAX_P_COST
    {
        return Err(VaultError::BadParams);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct KdfParams {
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub salt: [u8; SALT_LEN],
}

impl KdfParams {
    pub fn recommended() -> Self {
        let mut salt = [0u8; SALT_LEN];
        OsRng.fill_bytes(&mut salt);
        Self {
            m_cost: 65536,
            t_cost: 3,
            p_cost: 4,
            salt,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("vault file is too short")]
    TooShort,
    #[error("not a vault file")]
    BadMagic,
    #[error("unsupported vault version: {0}")]
    UnsupportedVersion(u16),
    #[error("invalid KDF parameters")]
    BadParams,
    #[error("wrong master password or corrupted vault")]
    DecryptFailed,
    #[error("serialization failed: {0}")]
    Serialize(String),
    #[error("io error: {0}")]
    Io(#[from] io::Error),
    #[error("vault already exists")]
    AlreadyExists,
}

pub fn derive_key(master: &str, params: &KdfParams) -> Result<Zeroizing<[u8; KEY_LEN]>, VaultError> {
    validate_params(params)?;
    let argon2_params = Params::new(
        params.m_cost,
        params.t_cost,
        params.p_cost,
        Some(KEY_LEN),
    )
    .map_err(|_| VaultError::BadParams)?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon2_params);
    let mut key = [0u8; KEY_LEN];
    argon2
        .hash_password_into(master.as_bytes(), &params.salt, &mut key)
        .map_err(|_| VaultError::DecryptFailed)?;
    Ok(Zeroizing::new(key))
}

fn seal(
    key: &[u8; KEY_LEN],
    params: &KdfParams,
    data: &VaultData,
) -> Result<Vec<u8>, VaultError> {
    let plaintext = serde_json::to_vec(data).map_err(|e| VaultError::Serialize(e.to_string()))?;
    let cipher = XChaCha20Poly1305::new_from_slice(key)
        .map_err(|_| VaultError::DecryptFailed)?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);

    let ciphertext = cipher
        .encrypt(XNonce::from_slice(&nonce_bytes), plaintext.as_slice())
        .map_err(|_| VaultError::DecryptFailed)?;

    let mut file = Vec::with_capacity(HEADER_LEN + NONCE_LEN + ciphertext.len());
    file.extend_from_slice(&MAGIC);
    file.extend_from_slice(&VERSION.to_le_bytes());
    file.extend_from_slice(&params.m_cost.to_le_bytes());
    file.extend_from_slice(&params.t_cost.to_le_bytes());
    file.extend_from_slice(&params.p_cost.to_le_bytes());
    file.extend_from_slice(&params.salt);
    file.extend_from_slice(&nonce_bytes);
    file.extend_from_slice(&ciphertext);
    Ok(file)
}

pub fn create_file(
    master: &str,
    params: &KdfParams,
    data: &VaultData,
) -> Result<Vec<u8>, VaultError> {
    let key = derive_key(master, params)?;
    seal(&key, params, data)
}

pub fn open_file(
    master: &str,
    bytes: &[u8],
) -> Result<(KdfParams, Zeroizing<[u8; KEY_LEN]>, VaultData), VaultError> {
    if bytes.len() < HEADER_LEN + NONCE_LEN + TAG_LEN {
        return Err(VaultError::TooShort);
    }
    if &bytes[0..4] != &MAGIC {
        return Err(VaultError::BadMagic);
    }
    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != VERSION {
        return Err(VaultError::UnsupportedVersion(version));
    }
    let m_cost = u32::from_le_bytes(bytes[6..10].try_into().unwrap());
    let t_cost = u32::from_le_bytes(bytes[10..14].try_into().unwrap());
    let p_cost = u32::from_le_bytes(bytes[14..18].try_into().unwrap());
    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&bytes[18..HEADER_LEN]);
    let params = KdfParams {
        m_cost,
        t_cost,
        p_cost,
        salt,
    };

    let key = derive_key(master, &params)?;
    let cipher = XChaCha20Poly1305::new_from_slice(&key[..])
        .map_err(|_| VaultError::DecryptFailed)?;
    let plaintext = cipher
        .decrypt(XNonce::from_slice(&bytes[HEADER_LEN..HEADER_LEN + NONCE_LEN]), &bytes[HEADER_LEN + NONCE_LEN..])
        .map_err(|_| VaultError::DecryptFailed)?;
    let data: VaultData =
        serde_json::from_slice(&plaintext).map_err(|_| VaultError::DecryptFailed)?;
    Ok((params, key, data))
}

pub fn save_file(
    key: &[u8; KEY_LEN],
    params: &KdfParams,
    data: &VaultData,
) -> Result<Vec<u8>, VaultError> {
    seal(key, params, data)
}

pub fn rekey_file(
    data: &VaultData,
    new_master: &str,
    new_params: &KdfParams,
) -> Result<Vec<u8>, VaultError> {
    let key = derive_key(new_master, new_params)?;
    seal(&key, new_params, data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Entry, VaultData};

    fn sample() -> VaultData {
        let mut d = VaultData::default();
        d.entries.push(Entry {
            id: "fixed-id".into(),
            title: "Site".into(),
            username: "user".into(),
            password: "hunter2".into(),
            url: "https://x".into(),
            notes: "note".into(),
            created_at: 1000,
            updated_at: 1000,
        });
        d
    }

    #[test]
    fn create_open_roundtrip_preserves_data_and_params() {
        let params = KdfParams::recommended();
        let file = create_file("master", &params, &sample()).unwrap();
        let (got_params, _key, data) = open_file("master", &file).unwrap();
        assert_eq!(got_params, params);
        assert_eq!(data, sample());
    }

    #[test]
    fn wrong_master_fails() {
        let file = create_file("master", &KdfParams::recommended(), &sample()).unwrap();
        assert!(open_file("wrong", &file).is_err());
    }

    #[test]
    fn tampered_ciphertext_fails() {
        let mut file = create_file("master", &KdfParams::recommended(), &sample()).unwrap();
        let last = file.len() - 1;
        file[last] ^= 0x01;
        assert!(matches!(
            open_file("master", &file),
            Err(VaultError::DecryptFailed)
        ));
    }

    #[test]
    fn truncated_file_fails_without_panic() {
        let file = create_file("master", &KdfParams::recommended(), &sample()).unwrap();
        let cut = file.len() - 5;
        assert!(open_file("master", &file[..cut]).is_err());
    }

    #[test]
    fn bad_magic_and_version_are_rejected() {
        let mut file = create_file("master", &KdfParams::recommended(), &sample()).unwrap();
        file[0] = b'X';
        assert!(matches!(
            open_file("master", &file),
            Err(VaultError::BadMagic)
        ));
        let mut file2 = create_file("master", &KdfParams::recommended(), &sample()).unwrap();
        file2[4..6].copy_from_slice(&99u16.to_le_bytes());
        assert!(matches!(
            open_file("master", &file2),
            Err(VaultError::UnsupportedVersion(99))
        ));
    }

    #[test]
    fn save_uses_new_nonce() {
        let params = KdfParams::recommended();
        let file1 = create_file("master", &params, &sample()).unwrap();
        let (_p, key, _) = open_file("master", &file1).unwrap();
        let file2 = save_file(&key, &params, &sample()).unwrap();
        assert_ne!(&file1[34..58], &file2[34..58]);
        assert_eq!(open_file("master", &file2).unwrap().2, sample());
    }

    #[test]
    fn rekey_allows_new_master_only() {
        let params = KdfParams::recommended();
        let file = rekey_file(&sample(), "new-master", &params).unwrap();
        assert!(open_file("new-master", &file).is_ok());
        assert!(open_file("master", &file).is_err());
    }

    #[test]
    fn derive_key_is_deterministic_for_same_params() {
        let p = KdfParams::recommended();
        assert_eq!(
            &*derive_key("m", &p).unwrap(),
            &*derive_key("m", &p).unwrap()
        );
        assert_ne!(
            &*derive_key("m", &p).unwrap(),
            &*derive_key("n", &p).unwrap()
        );
    }

    #[test]
    fn absurd_kdf_params_are_rejected() {
        let mut p = KdfParams::recommended();
        p.m_cost = 2_000_000;
        assert!(matches!(validate_params(&p), Err(VaultError::BadParams)));
        let mut p2 = KdfParams::recommended();
        p2.t_cost = 11;
        assert!(matches!(validate_params(&p2), Err(VaultError::BadParams)));
        let mut p3 = KdfParams::recommended();
        p3.p_cost = 17;
        assert!(matches!(validate_params(&p3), Err(VaultError::BadParams)));
        let ok = KdfParams::recommended();
        assert!(validate_params(&ok).is_ok());
    }
}
