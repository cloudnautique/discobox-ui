//! The enrolled desktop identity persists in the OS credential store.

use ed25519_dalek::{SigningKey, pkcs8::DecodePrivateKey};
use keyring::Entry;
use std::fs::OpenOptions;
use std::path::Path;
use std::sync::atomic::Ordering;
use zeroize::Zeroizing;

const SERVICE: &str = crate::brand::IDENTITY_SERVICE;
const ACCOUNT: &str = "client-identity-v1";

pub fn load() -> Result<SigningKey, String> {
    let legacy = super::super::paths::cli_state_dir().join("iroh").join("id_ed25519");
    let config = super::super::paths::config_dir();
    let result = load_securely(&legacy, &config);
    with_legacy_fallback(result, &legacy)
}

fn load_securely(legacy: &Path, config: &Path) -> Result<SigningKey, Error> {
    let entry = Entry::new(SERVICE, ACCOUNT).map_err(Error::Store)?;
    if let Some(key) = read(&entry)? {
        return Ok(key);
    }

    // Two Rune launches can reach an empty store together. Check again under
    // the lock. The lock file contains no credential data.
    std::fs::create_dir_all(config).map_err(Error::Lock)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(config.join("desktop-identity.lock"))
        .map_err(Error::Lock)?;
    lock.lock().map_err(Error::Lock)?;

    load_or_initialize(&entry, legacy)
}

fn with_legacy_fallback(result: Result<SigningKey, Error>, legacy: &Path) -> Result<SigningKey, String> {
    match result {
        Err(error @ (Error::Store(_) | Error::Lock(_))) => match legacy_key(legacy).map_err(|err| err.to_string())? {
            Some(key) => {
                super::LEGACY_USED.store(true, Ordering::Relaxed);
                Ok(key)
            }
            None => Err(error.to_string()),
        },
        other => other.map_err(|error| error.to_string()),
    }
}

fn load_or_initialize(entry: &Entry, legacy: &Path) -> Result<SigningKey, Error> {
    if let Some(key) = read(entry)? {
        return Ok(key);
    }
    let key = legacy_key(legacy)?.unwrap_or_else(|| SigningKey::generate(&mut rand::rngs::OsRng));
    let seed = Zeroizing::new(key.to_bytes());
    entry.set_secret(seed.as_ref()).map_err(Error::Store)?;
    match read(entry)? {
        Some(saved) if saved == key => Ok(saved),
        _ => Err(Error::Unconfirmed),
    }
}

fn legacy_key(path: &Path) -> Result<Option<SigningKey>, Error> {
    match std::fs::read_to_string(path) {
        Ok(pem) => {
            let pem = Zeroizing::new(pem);
            SigningKey::from_pkcs8_pem(&pem).map(Some).map_err(|e| Error::Legacy(format!("{}: {e}", path.display())))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::Legacy(format!("{}: {e}", path.display()))),
    }
}

fn read(entry: &Entry) -> Result<Option<SigningKey>, Error> {
    match entry.get_secret() {
        Ok(seed) => {
            let seed = Zeroizing::new(seed);
            let bytes = seed.as_slice().try_into().map_err(|_| Error::Invalid)?;
            Ok(Some(SigningKey::from_bytes(bytes)))
        }
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(Error::Store(e)),
    }
}

#[derive(Debug)]
enum Error {
    Store(keyring::Error),
    Lock(std::io::Error),
    Legacy(String),
    Invalid,
    Unconfirmed,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(error) => write!(f, "Could not access the Discobox identity in the OS secure store: {error}"),
            Self::Lock(error) => write!(f, "Could not lock the Discobox identity: {error}"),
            Self::Legacy(error) => f.write_str(error),
            Self::Invalid => f.write_str("The saved Iroh identity is invalid. It has not been replaced."),
            Self::Unconfirmed => f.write_str("The OS secure store did not confirm the saved Discobox identity."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::pkcs8::{EncodePrivateKey, spki::der::pem::LineEnding};

    fn mock_entry() -> Entry {
        Entry::new_with_credential(Box::new(keyring::mock::MockCredential::default()))
    }

    #[test]
    fn imports_the_existing_enrollment_and_prefers_the_saved_key_afterward() {
        let dir = std::env::temp_dir().join(format!("rune-identity-{}-{}", std::process::id(), rand::random::<u64>()));
        let legacy = dir.join("id_ed25519");
        let key = SigningKey::from_bytes(&[7; 32]);
        let pem = key.to_pkcs8_pem(LineEnding::LF).unwrap();
        super::super::super::paths::write_atomic(&legacy, pem.as_bytes(), true).unwrap();
        let entry = mock_entry();

        assert_eq!(load_or_initialize(&entry, &legacy).unwrap().verifying_key(), key.verifying_key());
        assert_eq!(std::fs::read_to_string(&legacy).unwrap(), pem.as_str());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(load_or_initialize(&entry, &legacy).unwrap().verifying_key(), key.verifying_key());
    }

    #[test]
    fn unavailable_store_uses_an_existing_cli_key_but_never_creates_one() {
        let dir = std::env::temp_dir().join(format!("rune-identity-fallback-{}", rand::random::<u64>()));
        let path = dir.join("id_ed25519");
        let key = SigningKey::from_bytes(&[8; 32]);
        let pem = key.to_pkcs8_pem(LineEnding::LF).unwrap();
        let unavailable =
            || Err(Error::Store(keyring::Error::NoStorageAccess(Box::new(std::io::Error::other("locked")))));
        assert!(with_legacy_fallback(unavailable(), &path).is_err());
        assert!(!path.exists());
        super::super::super::paths::write_atomic(&path, pem.as_bytes(), true).unwrap();
        assert_eq!(with_legacy_fallback(unavailable(), &path).unwrap().verifying_key(), key.verifying_key());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), pem.as_str());
        assert!(with_legacy_fallback(Err(Error::Invalid), &path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn generates_only_in_the_store_and_protects_an_invalid_saved_key() {
        let entry = mock_entry();
        let legacy = std::env::temp_dir().join(format!("rune-no-legacy-{}", rand::random::<u64>()));
        let key = load_or_initialize(&entry, &legacy).unwrap();
        assert!(!legacy.exists());
        assert_eq!(read(&entry).unwrap().unwrap().verifying_key(), key.verifying_key());

        entry.set_secret(b"invalid").unwrap();
        assert!(load_or_initialize(&entry, &legacy).is_err());
        assert_eq!(entry.get_secret().unwrap(), b"invalid");
    }

    #[test]
    #[ignore = "requires an unlocked OS credential store"]
    fn native_store_round_trip() {
        let account = format!("rune-identity-test-{}", rand::random::<u64>());
        let service = "ai.discobox.tests.rune-identity";
        let entry = Entry::new(service, &account).unwrap();
        let legacy = std::env::temp_dir().join(&account);
        let public = load_or_initialize(&entry, &legacy).unwrap().verifying_key();
        let same_entry = Entry::new(service, &account).unwrap();
        let loaded = read(&same_entry).unwrap();
        same_entry.delete_credential().unwrap();
        assert_eq!(loaded.unwrap().verifying_key(), public);
    }
}
