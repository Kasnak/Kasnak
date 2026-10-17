//! API keys in the OS keychain (Windows Credential Manager, macOS Keychain, Linux Secret
//! Service) via the `keyring` crate. Service `"kasnak"`, account = provider id.

use kasnak_core::{Error, Result};

/// Keychain service name.
pub const KEYCHAIN_SERVICE: &str = "kasnak";

fn entry(provider_id: &str) -> Result<keyring::Entry> {
    let id = provider_id.trim();
    if id.is_empty() || id.len() > 200 {
        return Err(Error::Invalid("provider id must be 1–200 characters".into()));
    }
    keyring::Entry::new(KEYCHAIN_SERVICE, id).map_err(keychain_error)
}

fn keychain_error(e: keyring::Error) -> Error {
    // Never include secrets: keyring errors only describe the platform failure.
    let detail = match &e {
        keyring::Error::NoStorageAccess(inner) | keyring::Error::PlatformFailure(inner) => {
            format!("the system keychain is not available ({inner})")
        }
        keyring::Error::BadEncoding(_) => "the stored key is not valid text".into(),
        keyring::Error::TooLong(..) => "the key is too long".into(),
        keyring::Error::Invalid(..) => "invalid keychain entry".into(),
        keyring::Error::Ambiguous(_) => "several keychain entries match".into(),
        _ => "keychain error".into(),
    };
    Error::Io(format!("Could not access the OS keychain: {detail}"))
}

pub(crate) fn store(provider_id: &str, key: &str) -> Result<()> {
    let key = key.trim();
    if key.is_empty() {
        return Err(Error::Invalid("the API key is empty".into()));
    }
    entry(provider_id)?.set_password(key).map_err(keychain_error)
}

pub(crate) fn load(provider_id: &str) -> Result<Option<String>> {
    match entry(provider_id)?.get_password() {
        Ok(k) => Ok(Some(k)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(keychain_error(e)),
    }
}

pub(crate) fn delete(provider_id: &str) -> Result<()> {
    match entry(provider_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(keychain_error(e)),
    }
}
