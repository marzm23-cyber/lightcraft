//! Where the B2 key lives: the OS keychain, never a file, a log or the repository.

use crate::error::{Result, err};
use std::fmt;

#[derive(Clone)]
pub struct Credentials {
    pub key_id: String,
    pub secret: String,
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Credentials { key_id: <hidden>, secret: <hidden> }")
    }
}

pub trait SecretStore {
    fn load(&self) -> Result<Option<Credentials>>;
    fn save(&self, creds: &Credentials) -> Result<()>;
}

/// In-memory store for tests.
#[derive(Default)]
pub struct MemoryStore(pub std::sync::Mutex<Option<Credentials>>);

impl SecretStore for MemoryStore {
    fn load(&self) -> Result<Option<Credentials>> {
        match self.0.lock() {
            Ok(g) => Ok(g.clone()),
            Err(_) => err("key store is poisoned"),
        }
    }
    fn save(&self, creds: &Credentials) -> Result<()> {
        match self.0.lock() {
            Ok(mut g) => {
                *g = Some(creds.clone());
                Ok(())
            }
            Err(_) => err("key store is poisoned"),
        }
    }
}

#[cfg(target_os = "macos")]
pub struct Keychain;

#[cfg(target_os = "macos")]
impl Keychain {
    fn entry() -> Result<keyring::Entry> {
        keyring::Entry::new("lightcraft-b2-backup", "application-key").map_err(|e| crate::error::Error(format!("keychain: {e}")))
    }
}

#[cfg(target_os = "macos")]
impl SecretStore for Keychain {
    fn load(&self) -> Result<Option<Credentials>> {
        match Self::entry()?.get_password() {
            Ok(text) => match text.split_once('\n') {
                Some((id, secret)) => Ok(Some(Credentials { key_id: id.to_string(), secret: secret.to_string() })),
                None => err("the keychain entry is damaged; run set-key again"),
            },
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => err(format!("keychain: {e}")),
        }
    }
    fn save(&self, creds: &Credentials) -> Result<()> {
        Self::entry()?.set_password(&format!("{}\n{}", creds.key_id, creds.secret)).map_err(|e| crate::error::Error(format!("keychain: {e}")))
    }
}

/// The store the command line uses. Only macOS has one; elsewhere it refuses.
pub fn os_store() -> Result<Box<dyn SecretStore>> {
    #[cfg(target_os = "macos")]
    {
        Ok(Box::new(Keychain))
    }
    #[cfg(not(target_os = "macos"))]
    {
        err("this build has no OS key store; the backup tool needs the macOS keychain")
    }
}
