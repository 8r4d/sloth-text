//! The helper token and the Writing Log's key, kept where each system keeps
//! secrets rather than in a settings file: the macOS Keychain (through the system's `security`
//! tool), Windows' Credential Manager, and on Linux a file in Writer's data
//! folder only you can read.

/// A secret: the name the system keeps it under, and its account (on
/// Linux, its file's name).
#[derive(Clone, Copy)]
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
pub struct Secret {
    service: &'static str,
    account: &'static str,
}

/// The web helper's token.
pub const HELPER: Secret = Secret { service: "Sloth Writer helper", account: "token" };
/// The Writing Log's key (see writing_log.rs).
pub const LOG: Secret = Secret { service: "Sloth Writer writing log", account: "log-key" };

/// The saved token, or an empty string.
pub fn load_token() -> String {
    load(HELPER)
}

/// Save the token (or remove it, if empty). Returns whether it worked.
pub fn save_token(token: &str) -> bool {
    save(HELPER, token)
}

/// A saved secret, or an empty string.
pub fn load(secret: Secret) -> String {
    system::load(secret).map(|t| t.trim().to_owned()).unwrap_or_default()
}

/// Save a secret (or remove it, if empty). Returns whether it worked.
pub fn save(secret: Secret, value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() {
        system::delete(secret);
        return true;
    }
    system::save(secret, value)
}

#[cfg(target_os = "macos")]
mod system {
    use super::Secret;
    use std::process::Command;

    fn security(args: &[&str]) -> Option<std::process::Output> {
        Command::new("/usr/bin/security").args(args).output().ok().filter(|o| o.status.success())
    }

    pub fn load(s: Secret) -> Option<String> {
        security(&["find-generic-password", "-s", s.service, "-a", s.account, "-w"]).map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    }

    pub fn save(s: Secret, value: &str) -> bool {
        security(&["add-generic-password", "-U", "-s", s.service, "-a", s.account, "-w", value]).is_some()
    }

    pub fn delete(s: Secret) {
        let _ = security(&["delete-generic-password", "-s", s.service, "-a", s.account]);
    }
}

#[cfg(windows)]
mod system {
    use super::Secret;

    fn entry(s: Secret) -> Option<keyring::Entry> {
        keyring::Entry::new(s.service, s.account).ok()
    }

    pub fn load(s: Secret) -> Option<String> {
        entry(s)?.get_password().ok()
    }

    pub fn save(s: Secret, value: &str) -> bool {
        entry(s).is_some_and(|e| e.set_password(value).is_ok())
    }

    pub fn delete(s: Secret) {
        if let Some(e) = entry(s) {
            let _ = e.delete_credential();
        }
    }
}

/// Linux and the rest: a file only this user can read. (The desktop's
/// keyring would be better, but needs D-Bus libraries to build.)
#[cfg(not(any(target_os = "macos", windows)))]
mod system {
    use super::Secret;
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::PathBuf;

    /// The helper's token kept its old file name.
    fn path(s: Secret) -> Option<PathBuf> {
        let name = if s.account == "token" { "helper-token" } else { s.account };
        crate::places::data_dir().map(|d| d.join(name))
    }

    pub fn load(s: Secret) -> Option<String> {
        fs::read_to_string(path(s)?).ok()
    }

    pub fn save(s: Secret, token: &str) -> bool {
        let Some(path) = path(s) else { return false };
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let _ = fs::remove_file(&path); // so the new one is made private
            let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
            file.write_all(token.as_bytes())
        };
        write().is_ok()
    }

    pub fn delete(s: Secret) {
        if let Some(path) = path(s) {
            let _ = fs::remove_file(path);
        }
    }
}
