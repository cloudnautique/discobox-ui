//! The enrolled desktop identity persists in the OS credential store.

use ed25519_dalek::{SigningKey, pkcs8::DecodePrivateKey, pkcs8::EncodePrivateKey};
use keyring::Entry;
use std::fs::OpenOptions;
use std::path::Path;
use std::sync::atomic::Ordering;
use zeroize::Zeroizing;

const SERVICE: &str = "ai.discobox.desktop.iroh";
const ACCOUNT: &str = "client-identity-v1";

pub fn load() -> Result<SigningKey, super::Failure> {
    let legacy = super::super::paths::cli_state_dir().join("iroh").join("id_ed25519");
    let config = super::super::paths::config_dir();
    let file = super::file_path();
    let marker = store_marker(&file);
    let result = retrying(
        || load_securely(&[&legacy, &file], &config),
        cfg!(any(target_os = "macos", target_os = "windows")),
        STORE_TRIES,
        STORE_PAUSE,
    );
    let key = with_file_fallback(with_legacy_fallback(result, &legacy), &file, &marker).and_then(|key| {
        // Only a key the store really gave is noted, and a note that can't be kept fails the load:
        // without it a later, briefly unavailable store could mint a second identity.
        if super::legacy_used() || super::file_used().is_some() {
            return Ok(key);
        }
        note_in_store(&marker).map_err(|e| super::Failure {
            step: super::super::diagnosis::Step::KeyCreate,
            message: format!(
                "Could not record that the Discobox identity is in the OS secure store ({}): {e}. Nothing was changed.",
                marker.display()
            ),
        })?;
        Ok(key)
    });
    match &key {
        Ok(_) if super::legacy_used() => {
            crate::diag::log("identity", "using the CLI key: the OS secure store is unavailable")
        }
        Ok(_) if super::file_used().is_some() => crate::diag::log(
            "identity",
            format!("using the identity file {}: the OS secure store is unavailable", file.display()),
        ),
        Ok(_) => crate::diag::log("identity", "using the key in the OS secure store"),
        Err(failure) => crate::diag::log("identity", format!("no identity: {}", failure.message)),
    }
    key
}

/// A secret service that is still starting, or a bus that blinked, answers `PlatformFailure` like
/// one that isn't installed. Where that error means "no store" it would mint a second identity for
/// an upgrade that enrolled the first before the marker existed (cx:t19), so it is asked again a
/// few times first. Any other failure is final at once.
const STORE_TRIES: u32 = 4;
const STORE_PAUSE: std::time::Duration = std::time::Duration::from_millis(400);

fn retrying<T>(
    mut attempt: impl FnMut() -> Result<T, Error>,
    keychain: bool,
    tries: u32,
    pause: std::time::Duration,
) -> Result<T, Error> {
    let mut left = tries;
    loop {
        match attempt() {
            Err(error @ Error::Store(keyring::Error::PlatformFailure(_))) if !keychain && left > 1 => {
                left -= 1;
                drop(error);
                std::thread::sleep(pause);
            }
            other => return other,
        }
    }
}

/// With the OS secure store unavailable (no secret service, a locked keychain) and no CLI key to
/// borrow, keep the identity in a private file in the app's state directory instead of failing.
/// A new key is made only when the failure says it may be (`Refused::may_mint`): the platform has
/// no store, or a reachable store was empty. A locked store, one that holds an invalid key and one
/// that didn't confirm a write all fail instead, and a file that isn't a key is never replaced.
fn with_file_fallback(
    result: Result<SigningKey, Refused>,
    path: &Path,
    marker: &Path,
) -> Result<SigningKey, super::Failure> {
    use super::super::diagnosis::Step;
    let refused = match result {
        Ok(key) => return Ok(key),
        Err(refused) => refused,
    };
    let failure = refused.failure;
    if !refused.may_mint {
        return Err(failure);
    }
    let fail = |step, message: String| super::Failure { step, message };
    match legacy_key(path) {
        Ok(Some(key)) => {
            mark_file(path);
            return Ok(key);
        }
        Ok(None) => {}
        Err(e) => return Err(fail(Step::KeyRead, format!("{e} It has not been replaced."))),
    }
    // The identity was enrolled from the secure store, which just can't be read now: a new one
    // would be a stranger to the server. Wait for the store instead.
    // A marker that can't be checked counts as there.
    if marker.try_exists().unwrap_or(true) {
        return Err(fail(
            Step::KeyRead,
            format!("{} The enrolled identity is in it, so a new one has not been made.", failure.message),
        ));
    }
    let key = SigningKey::generate(&mut rand::rngs::OsRng);
    let pem = key
        .to_pkcs8_pem(ed25519_dalek::pkcs8::spki::der::pem::LineEnding::LF)
        .map_err(|e| fail(Step::KeyCreate, format!("Could not encode the Discobox identity: {e}")))?;
    match create_private(path, pem.as_bytes()) {
        Ok(()) => {
            mark_file(path);
            Ok(key)
        }
        // Another launch made one first: use it.
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => match legacy_key(path) {
            Ok(Some(key)) => {
                mark_file(path);
                Ok(key)
            }
            _ => Err(failure),
        },
        Err(e) => {
            Err(fail(Step::KeyCreate, format!("{} Saving it in {} failed too: {e}", failure.message, path.display())))
        }
    }
}

/// Where it is recorded that this desktop's identity was last read from the OS secure store.
fn store_marker(file: &Path) -> std::path::PathBuf {
    file.with_file_name("identity-in-store")
}

/// From now on a store that is briefly unavailable must not mint a second identity.
fn note_in_store(marker: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    {
        let _ = marker;
        Ok(())
    }
    #[cfg(not(test))]
    write_marker(marker)
}

fn write_marker(marker: &Path) -> std::io::Result<()> {
    if marker.try_exists()? {
        return Ok(());
    }
    if let Some(dir) = marker.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(marker, b"The enrolled identity is kept in the OS secure store.\n")
}

fn mark_file(path: &Path) {
    #[cfg(test)]
    let _ = path;
    #[cfg(not(test))]
    if let Ok(mut used) = super::FILE_USED.lock() {
        *used = Some(path.to_path_buf());
    }
}

/// Create `path` (0600 from the start, in a 0700 directory), failing if it exists.
fn create_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// `sources` are the keys an empty store takes over, in order: the CLI's, then the file this
/// desktop kept while the store was unavailable.
fn load_securely(sources: &[&Path], config: &Path) -> Result<SigningKey, Error> {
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

    load_or_initialize(&entry, sources)
}

/// A load that failed, and whether it may be answered by making a new key (`Error::may_mint`).
#[derive(Debug)]
struct Refused {
    failure: super::Failure,
    may_mint: bool,
}

impl Refused {
    fn of(error: &Error) -> Self {
        Self { failure: error.failure(), may_mint: error.may_mint() }
    }
}

fn with_legacy_fallback(result: Result<SigningKey, Error>, legacy: &Path) -> Result<SigningKey, Refused> {
    match result {
        Err(error @ (Error::Store(_) | Error::Lock(_) | Error::Write { .. })) => {
            match legacy_key(legacy).map_err(|err| Refused::of(&err))? {
                Some(key) => {
                    super::LEGACY_USED.store(true, Ordering::Relaxed);
                    Ok(key)
                }
                None => Err(Refused::of(&error)),
            }
        }
        other => other.map_err(|error| Refused::of(&error)),
    }
}

fn load_or_initialize(entry: &Entry, sources: &[&Path]) -> Result<SigningKey, Error> {
    if let Some(key) = read(entry)? {
        return Ok(key);
    }
    // An identity already enrolled elsewhere moves into the store; only with none is one made.
    let mut imported = None;
    for source in sources {
        if let Some(key) = legacy_key(source)? {
            imported = Some(key);
            break;
        }
    }
    let import = imported.is_some();
    let key = imported.unwrap_or_else(|| SigningKey::generate(&mut rand::rngs::OsRng));
    let seed = Zeroizing::new(key.to_bytes());
    entry.set_secret(seed.as_ref()).map_err(|error| Error::Write { error, import })?;
    match read(entry)? {
        Some(saved) if saved == key => Ok(saved),
        _ => Err(Error::Unconfirmed { import }),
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
    /// Reading the store failed.
    Store(keyring::Error),
    Lock(std::io::Error),
    /// Writing the new key to the store failed; `import` says it was the CLI's key.
    Write {
        error: keyring::Error,
        import: bool,
    },
    Legacy(String),
    Invalid,
    Unconfirmed {
        import: bool,
    },
}

impl Error {
    /// Whether a new identity may be made after this: the platform has no store (the secret
    /// service isn't running), or a reachable store was empty and could not be written or locked.
    /// A locked or refusing store, an invalid key and an unconfirmed write may all hold the
    /// enrolled key, so a new one would be a stranger to the server.
    fn may_mint(&self) -> bool {
        self.may_mint_on(cfg!(any(target_os = "macos", target_os = "windows")))
    }

    /// `keychain`: the platform's store is always there (macOS Keychain, Windows Credential
    /// Manager). There `PlatformFailure` is the catch-all for a cancelled or denied prompt, which
    /// leaves the enrolled key in the store, so it never means "no store"; only on the platforms
    /// whose store is a service that may not be running (Linux's secret service) does it.
    fn may_mint_on(&self, keychain: bool) -> bool {
        match self {
            Self::Store(keyring::Error::PlatformFailure(_)) => !keychain,
            Self::Lock(_) | Self::Write { .. } => true,
            _ => false,
        }
    }

    /// The step it failed in, with the message to show.
    fn failure(&self) -> super::Failure {
        use super::super::diagnosis::Step;
        let step = match self {
            Self::Store(_) | Self::Invalid => Step::KeyRead,
            Self::Lock(_) => Step::KeyCreate,
            Self::Write { import, .. } | Self::Unconfirmed { import } => {
                if *import {
                    Step::KeyImport
                } else {
                    Step::KeyCreate
                }
            }
            Self::Legacy(_) => Step::KeyImport,
        };
        super::Failure { step, message: self.to_string() }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(error) => {
                write!(f, "Could not access the Discobox identity in the OS secure store: {error}")?;
                if !self.may_mint() {
                    f.write_str(" No new identity was made: unlock the store and try again.")?;
                }
                Ok(())
            }
            Self::Write { error, .. } => {
                write!(f, "Could not save the Discobox identity in the OS secure store: {error}")
            }
            Self::Lock(error) => write!(f, "Could not lock the Discobox identity: {error}"),
            Self::Legacy(error) => f.write_str(error),
            Self::Invalid => f.write_str("The saved Iroh identity is invalid. It has not been replaced."),
            Self::Unconfirmed { .. } => f.write_str("The OS secure store did not confirm the saved Discobox identity."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::pkcs8::{EncodePrivateKey, spki::der::pem::LineEnding};

    #[test]
    fn a_refusing_keychain_never_mints_a_second_identity_but_a_missing_secret_service_may() {
        let refused = || Error::Store(keyring::Error::PlatformFailure("denied".into()));
        assert!(!refused().may_mint_on(true), "macOS/Windows: PlatformFailure is a refusal, not 'no store'");
        assert!(refused().may_mint_on(false), "Linux: the secret service isn't running");
        assert!(!Error::Invalid.may_mint_on(false) && !Error::Invalid.may_mint_on(true));
    }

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

        assert_eq!(load_or_initialize(&entry, &[&legacy]).unwrap().verifying_key(), key.verifying_key());
        assert_eq!(std::fs::read_to_string(&legacy).unwrap(), pem.as_str());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(load_or_initialize(&entry, &[&legacy]).unwrap().verifying_key(), key.verifying_key());
    }

    #[test]
    fn unavailable_store_uses_an_existing_cli_key_but_never_creates_one() {
        let dir = std::env::temp_dir().join(format!("rune-identity-fallback-{}", rand::random::<u64>()));
        let path = dir.join("id_ed25519");
        let key = SigningKey::from_bytes(&[8; 32]);
        let pem = key.to_pkcs8_pem(LineEnding::LF).unwrap();
        let unavailable_error =
            || Err(Error::Store(keyring::Error::NoStorageAccess(Box::new(std::io::Error::other("locked")))));
        assert!(with_legacy_fallback(unavailable_error(), &path).is_err());
        assert!(!path.exists());
        super::super::super::paths::write_atomic(&path, pem.as_bytes(), true).unwrap();
        assert_eq!(with_legacy_fallback(unavailable_error(), &path).unwrap().verifying_key(), key.verifying_key());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), pem.as_str());
        assert!(with_legacy_fallback(Err(Error::Invalid), &path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The store can't hold an identity yet, so a new key may be made. On Linux that is the secret
    /// service not running (`PlatformFailure`). The macOS Keychain and the Windows Credential
    /// Manager are always there, and `PlatformFailure` is their refusal (it never mints), so
    /// there it is a reachable, empty store that can't be written.
    fn unavailable() -> Refused {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let error = Error::Write {
            error: keyring::Error::NoStorageAccess(Box::new(std::io::Error::other("read only"))),
            import: false,
        };
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let error = Error::Store(keyring::Error::PlatformFailure(Box::new(std::io::Error::other("no service"))));
        Refused::of(&error)
    }

    fn blink() -> Error {
        Error::Store(keyring::Error::PlatformFailure(Box::new(std::io::Error::other("bus blinked"))))
    }

    /// cx:t19: a store that answers on the second try is the store, not an absent one.
    #[test]
    fn a_store_that_blinks_is_asked_again_before_anything_is_minted() {
        let mut calls = 0;
        let got = retrying(
            || {
                calls += 1;
                if calls < 3 { Err(blink()) } else { Ok(calls) }
            },
            false,
            4,
            std::time::Duration::ZERO,
        );
        assert_eq!(got.unwrap(), 3);
        let mut calls = 0;
        let gone = retrying(
            || -> Result<u32, Error> {
                calls += 1;
                Err(blink())
            },
            false,
            4,
            std::time::Duration::ZERO,
        );
        assert!(gone.is_err() && calls == 4, "it gives up after four answers");
        let mut calls = 0;
        let _ = retrying(
            || -> Result<u32, Error> {
                calls += 1;
                Err(blink())
            },
            true,
            4,
            std::time::Duration::ZERO,
        );
        assert_eq!(calls, 1, "a keychain's refusal is final at once");
    }

    /// The per-platform rule, through the fallback itself: a `PlatformFailure` mints a file key on
    /// Linux (no secret service) and never on macOS or Windows (a refusing keychain).
    #[test]
    fn a_platform_failure_mints_only_where_the_store_can_be_absent() {
        let dir = std::env::temp_dir().join(format!("rune-identity-platform-{}", rand::random::<u64>()));
        let file = dir.join("desktop-identity.pem");
        let refused = Refused::of(&Error::Store(keyring::Error::PlatformFailure(Box::new(std::io::Error::other("x")))));
        let result = with_file_fallback(Err(refused), &file, &store_marker(&file));
        if cfg!(any(target_os = "macos", target_os = "windows")) {
            assert!(result.is_err() && !file.exists(), "a refusing keychain mints nothing");
        } else {
            assert!(result.is_ok() && file.exists(), "no secret service: the file holds the identity");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The store is there and refuses (locked, or the person said no): it may hold the key.
    fn locked() -> Refused {
        Refused::of(&Error::Store(keyring::Error::NoStorageAccess(Box::new(std::io::Error::other("locked")))))
    }

    #[test]
    fn an_unavailable_store_keeps_the_identity_in_a_private_file_and_reuses_it() {
        let dir = std::env::temp_dir().join(format!("rune-identity-file-{}", rand::random::<u64>()));
        let path = dir.join("state").join("desktop-identity.pem");
        let first = with_file_fallback(Err(unavailable()), &path, &store_marker(&path)).unwrap();
        assert!(path.exists(), "the key is kept");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(std::fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
        }
        let again = with_file_fallback(Err(unavailable()), &path, &store_marker(&path)).unwrap();
        assert_eq!(first.verifying_key(), again.verifying_key(), "the same identity on the next launch");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The identity was enrolled while the store was unavailable (kept in the file); the store is
    /// back and empty. It takes the file's key over instead of making a stranger to the server.
    #[test]
    fn a_store_that_comes_back_empty_takes_over_the_enrolled_file_key() {
        let dir = std::env::temp_dir().join(format!("rune-identity-return-{}", rand::random::<u64>()));
        let file = dir.join("desktop-identity.pem");
        let missing_cli = dir.join("cli").join("id_ed25519");
        let enrolled = with_file_fallback(Err(unavailable()), &file, &store_marker(&file)).unwrap();
        let entry = mock_entry();
        let now = load_or_initialize(&entry, &[&missing_cli, &file]).unwrap();
        assert_eq!(now.verifying_key(), enrolled.verifying_key(), "the same identity, now in the store");
        assert_eq!(read(&entry).unwrap().unwrap().verifying_key(), enrolled.verifying_key());
        // A CLI key still comes first.
        let cli = dir.join("cli-key");
        let cli_key = SigningKey::from_bytes(&[9; 32]);
        super::super::super::paths::write_atomic(&cli, cli_key.to_pkcs8_pem(LineEnding::LF).unwrap().as_bytes(), true)
            .unwrap();
        let fresh = mock_entry();
        assert_eq!(load_or_initialize(&fresh, &[&cli, &file]).unwrap().verifying_key(), cli_key.verifying_key());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The reverse: enrolled from the store, which is briefly unavailable on a later launch. No
    /// second identity is made in a file; the failure says to wait for the store.
    #[test]
    fn an_enrolled_store_key_that_is_briefly_unavailable_is_not_replaced() {
        let dir = std::env::temp_dir().join(format!("rune-identity-away-{}", rand::random::<u64>()));
        let file = dir.join("desktop-identity.pem");
        let marker = store_marker(&file);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&marker, b"in the store").unwrap();
        let failure = with_file_fallback(Err(unavailable()), &file, &marker).unwrap_err();
        assert!(failure.message.contains("a new one has not been made"), "{}", failure.message);
        assert!(!file.exists(), "no identity file was made");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// L3: a new identity is made only when the platform has no store or a reachable store was
    /// empty. A locked or refusing store, an unconfirmed write and an invalid key might each hold
    /// the enrolled key, so none of them mints one (the old check matched the message text, which
    /// all of them share).
    #[test]
    fn only_a_missing_store_or_an_empty_one_makes_a_new_identity() {
        let dir = std::env::temp_dir().join(format!("rune-identity-mint-{}", rand::random::<u64>()));
        let file = dir.join("desktop-identity.pem");
        let marker = store_marker(&file);
        for refused in [
            locked(),
            Refused::of(&Error::Unconfirmed { import: false }),
            Refused::of(&Error::Invalid),
            Refused::of(&Error::Legacy("x".into())),
        ] {
            assert!(with_file_fallback(Err(refused), &file, &marker).is_err());
            assert!(!file.exists(), "no identity file was made");
        }
        let locked_says = locked().failure.message;
        assert!(locked_says.contains("No new identity was made"), "{locked_says}");
        // No store on the platform, and an empty store that can't be written, may.
        assert!(with_file_fallback(Err(unavailable()), &file, &marker).is_ok());
        std::fs::remove_file(&file).unwrap();
        let write = Error::Write {
            error: keyring::Error::NoStorageAccess(Box::new(std::io::Error::other("read only"))),
            import: false,
        };
        assert!(with_file_fallback(Err(Refused::of(&write)), &file, &marker).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// CC2: a marker that can't be checked or written fails closed instead of allowing a second
    /// identity.
    #[cfg(unix)]
    #[test]
    fn a_marker_that_cannot_be_checked_or_written_fails_closed() {
        let dir = std::env::temp_dir().join(format!("rune-identity-marker-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        // A file where the marker's directory should be: the check errors, it isn't "absent".
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        let marker = blocker.join("identity-in-store");
        let file = dir.join("desktop-identity.pem");
        let failure = with_file_fallback(Err(unavailable()), &file, &marker).unwrap_err();
        assert!(failure.message.contains("a new one has not been made"), "{}", failure.message);
        assert!(!file.exists());
        assert!(write_marker(&marker).is_err(), "and writing it says why");
        let fine = dir.join("ok").join("identity-in-store");
        write_marker(&fine).unwrap();
        assert!(fine.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_file_fallback_never_replaces_a_broken_file_or_covers_other_failures() {
        let dir = std::env::temp_dir().join(format!("rune-identity-file-bad-{}", rand::random::<u64>()));
        let path = dir.join("desktop-identity.pem");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, b"not a key").unwrap();
        let failure = with_file_fallback(Err(unavailable()), &path, &store_marker(&path)).unwrap_err();
        assert!(failure.message.contains("has not been replaced"), "{}", failure.message);
        assert_eq!(std::fs::read(&path).unwrap(), b"not a key");
        // A store that holds an invalid key is not "unavailable": no file is made.
        let other = dir.join("other.pem");
        assert!(with_file_fallback(Err(Refused::of(&Error::Invalid)), &other, &store_marker(&other)).is_err());
        assert!(!other.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn generates_only_in_the_store_and_protects_an_invalid_saved_key() {
        let entry = mock_entry();
        let legacy = std::env::temp_dir().join(format!("rune-no-legacy-{}", rand::random::<u64>()));
        let key = load_or_initialize(&entry, &[&legacy]).unwrap();
        assert!(!legacy.exists());
        assert_eq!(read(&entry).unwrap().unwrap().verifying_key(), key.verifying_key());

        entry.set_secret(b"invalid").unwrap();
        assert!(load_or_initialize(&entry, &[&legacy]).is_err());
        assert_eq!(entry.get_secret().unwrap(), b"invalid");
    }

    #[test]
    #[ignore = "requires an unlocked OS credential store"]
    fn native_store_round_trip() {
        let account = format!("rune-identity-test-{}", rand::random::<u64>());
        let service = "ai.discobox.tests.rune-identity";
        let entry = Entry::new(service, &account).unwrap();
        let legacy = std::env::temp_dir().join(&account);
        let public = load_or_initialize(&entry, &[&legacy]).unwrap().verifying_key();
        let same_entry = Entry::new(service, &account).unwrap();
        let loaded = read(&same_entry).unwrap();
        same_entry.delete_credential().unwrap();
        assert_eq!(loaded.unwrap().verifying_key(), public);
    }

    /// A store that reads as empty and refuses to be written, or can't even be read.
    struct Locked {
        readable: bool,
    }

    impl keyring::credential::CredentialApi for Locked {
        fn set_secret(&self, _: &[u8]) -> keyring::Result<()> {
            Err(keyring::Error::NoStorageAccess(Box::new(std::io::Error::other("locked"))))
        }
        fn get_secret(&self) -> keyring::Result<Vec<u8>> {
            if self.readable {
                Err(keyring::Error::NoEntry)
            } else {
                Err(keyring::Error::NoStorageAccess(Box::new(std::io::Error::other("locked"))))
            }
        }
        fn delete_credential(&self) -> keyring::Result<()> {
            Ok(())
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    fn step_of(result: Result<SigningKey, Error>) -> crate::net::diagnosis::Step {
        result.unwrap_err().failure().step
    }

    #[test]
    fn a_failure_names_the_key_store_step_that_failed() {
        use crate::net::diagnosis::Step;
        let dir = std::env::temp_dir().join(format!("rune-identity-steps-{}", rand::random::<u64>()));
        let none = dir.join("absent");
        let readable = Entry::new_with_credential(Box::new(Locked { readable: true }));
        let unreadable = Entry::new_with_credential(Box::new(Locked { readable: false }));

        // Reading the store fails.
        assert_eq!(step_of(load_or_initialize(&unreadable, &[&none])), Step::KeyRead);
        // An empty store that won't take a new key: creating.
        assert_eq!(step_of(load_or_initialize(&readable, &[&none])), Step::KeyCreate);
        // An empty store that won't take the CLI's key: importing.
        let cli = dir.join("id_ed25519");
        let pem = SigningKey::from_bytes(&[9; 32]).to_pkcs8_pem(LineEnding::LF).unwrap();
        super::super::super::paths::write_atomic(&cli, pem.as_bytes(), true).unwrap();
        assert_eq!(step_of(load_or_initialize(&readable, &[&cli])), Step::KeyImport);
        // A CLI key that isn't a key: importing, and it isn't replaced.
        let broken = dir.join("broken");
        super::super::super::paths::write_atomic(&broken, b"not a key", true).unwrap();
        assert_eq!(step_of(load_or_initialize(&mock_entry(), &[&broken])), Step::KeyImport);
        // A saved key that isn't one: reading.
        let entry = mock_entry();
        entry.set_secret(b"invalid").unwrap();
        assert_eq!(step_of(load_or_initialize(&entry, &[&none])), Step::KeyRead);
        // With no CLI key to fall back on, the failure the person sees is the store's.
        let failure = with_legacy_fallback(Err(Error::Store(keyring::Error::NoEntry)), &none).unwrap_err().failure;
        assert_eq!(failure.step, Step::KeyRead);
        assert!(failure.message.contains("OS secure store"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
