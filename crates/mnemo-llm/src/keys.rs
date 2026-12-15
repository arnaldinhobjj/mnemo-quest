//! Where API keys live: one per service (Anthropic for Claude, Google's Gemini API for
//! explainer videos, and the local AI's server when it asks for one).
//!
//! Looked up in this order: the service's environment variable (`ANTHROPIC_API_KEY`,
//! `GEMINI_API_KEY` or `GOOGLE_API_KEY`), then the key saved from the
//! app. On macOS a saved key goes in the login Keychain (service `Mnemo`, account named
//! after the service, e.g. `anthropic`); on other systems in `<dir>/<service>.key`, readable
//! only by the user.

use std::path::{Path, PathBuf};

/// Where a key came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Environment,
    Saved,
}

/// A service with its own API key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Service {
    Anthropic,
    /// Google's Gemini API (video).
    Gemini,
    /// The local AI's server, for the few that ask for a key (Ollama and LM Studio don't).
    Local,
}

impl Service {
    /// Keychain account and key file name.
    pub fn name(self) -> &'static str {
        match self {
            Service::Anthropic => "anthropic",
            Service::Gemini => "gemini",
            Service::Local => "local",
        }
    }

    /// Environment variables checked first, in order.
    pub fn env_vars(self) -> &'static [&'static str] {
        match self {
            Service::Anthropic => &["ANTHROPIC_API_KEY"],
            Service::Gemini => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
            Service::Local => &[crate::local::KEY_VAR],
        }
    }
}

pub struct KeyStore {
    /// Folder for the key file on systems without the macOS Keychain.
    dir: PathBuf,
    service: Service,
}

impl KeyStore {
    /// The Anthropic key (Claude).
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self::for_service(dir, Service::Anthropic)
    }

    pub fn for_service(dir: impl Into<PathBuf>, service: Service) -> Self {
        KeyStore {
            dir: dir.into(),
            service,
        }
    }

    pub fn service(&self) -> Service {
        self.service
    }

    /// The key to use, if there is one.
    pub fn get(&self) -> Option<(String, Source)> {
        for var in self.service.env_vars() {
            if let Some(k) = std::env::var(var)
                .ok()
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty())
            {
                return Some((k, Source::Environment));
            }
        }
        self.load().map(|k| (k, Source::Saved))
    }

    pub fn save(&self, key: &str) -> Result<(), String> {
        let key = clean(key).ok_or("That doesn't look like an API key.")?;
        imp::save(&self.dir, self.service.name(), &key)
    }

    pub fn forget(&self) -> Result<(), String> {
        imp::forget(&self.dir, self.service.name())
    }

    fn load(&self) -> Option<String> {
        imp::load(&self.dir, self.service.name()).and_then(|k| clean(&k))
    }
}

/// Trims a pasted key; rejects empty text and anything with spaces or line breaks inside.
pub fn clean(key: &str) -> Option<String> {
    let k = key.trim();
    (!k.is_empty() && k.len() <= 512 && !k.chars().any(char::is_whitespace)).then(|| k.into())
}

/// "sk-ant-…a1b2": enough to recognise a key without showing it.
pub fn masked(key: &str) -> String {
    let tail: String = key
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let head: String = key.chars().take(7).collect();
    format!("{head}…{tail}")
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;

    fn entry(name: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new("Mnemo", name).map_err(|e| e.to_string())
    }

    pub fn save(_: &Path, name: &str, key: &str) -> Result<(), String> {
        entry(name)?.set_password(key).map_err(|e| e.to_string())
    }

    pub fn load(_: &Path, name: &str) -> Option<String> {
        entry(name).ok()?.get_password().ok()
    }

    pub fn forget(_: &Path, name: &str) -> Result<(), String> {
        match entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::*;

    fn file(dir: &Path, name: &str) -> PathBuf {
        dir.join(format!("{name}.key"))
    }

    pub fn save(dir: &Path, name: &str, key: &str) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let path = file(dir, name);
        let tmp = path.with_extension("tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        {
            use std::io::Write;
            let mut f = options.open(&tmp).map_err(|e| e.to_string())?;
            f.write_all(key.as_bytes()).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }

    pub fn load(dir: &Path, name: &str) -> Option<String> {
        std::fs::read_to_string(file(dir, name)).ok()
    }

    pub fn forget(dir: &Path, name: &str) -> Result<(), String> {
        match std::fs::remove_file(file(dir, name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_and_masks_keys() {
        assert_eq!(clean("  sk-ant-abc123\n").as_deref(), Some("sk-ant-abc123"));
        assert_eq!(clean("   "), None);
        assert_eq!(clean("two words"), None);
        assert_eq!(masked("sk-ant-api03-secretpart-a1b2"), "sk-ant-…a1b2");
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn saves_privately_and_forgets() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("mnemo-keys-{}", std::process::id()));
        let store = KeyStore::new(&dir);
        assert!(store.save("bad key").is_err());
        store.save(" sk-ant-test-1234 ").unwrap();
        assert_eq!(store.load().as_deref(), Some("sk-ant-test-1234"));
        let mode = std::fs::metadata(dir.join("anthropic.key"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        store.forget().unwrap();
        store.forget().unwrap();
        assert_eq!(store.load(), None);
        // Each service keeps its own key.
        let gemini = KeyStore::for_service(&dir, Service::Gemini);
        gemini.save("AIza-test-key").unwrap();
        assert!(dir.join("gemini.key").exists());
        assert_eq!(gemini.load().as_deref(), Some("AIza-test-key"));
        assert_eq!(store.load(), None);
        gemini.forget().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
