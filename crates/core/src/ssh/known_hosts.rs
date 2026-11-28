use std::{
    fs::OpenOptions,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

use anyhow::{Context, Result, bail, ensure};
use fs2::FileExt;
use hmac::{Hmac, Mac};
use russh::keys::{
    PublicKey,
    ssh_key::known_hosts::{Entry, HostPatterns, Marker},
};
use sha1::Sha1;

#[derive(Debug, PartialEq, Eq)]
pub enum KeyStatus {
    Known,
    Unknown,
    Changed,
    Revoked,
    CertificateAuthority,
}

fn host_name(host: &str, port: u16) -> String {
    if port == 22 {
        host.to_ascii_lowercase()
    } else {
        format!("[{}]:{port}", host.to_ascii_lowercase())
    }
}

/// OpenSSH patterns use only `*` and `?`; brackets in [host]:port are literal.
fn glob_matches(pattern: &str, host: &str) -> bool {
    let (pattern, host) = (pattern.as_bytes(), host.as_bytes());
    let (mut p, mut h, mut star, mut retry) = (0, 0, None, 0);
    while h < host.len() {
        if p < pattern.len() && (pattern[p] == b'?' || pattern[p].eq_ignore_ascii_case(&host[h])) {
            p += 1;
            h += 1;
        } else if p < pattern.len() && pattern[p] == b'*' {
            star = Some(p);
            p += 1;
            retry = h;
        } else if let Some(s) = star {
            retry += 1;
            h = retry;
            p = s + 1;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == b'*' {
        p += 1;
    }
    p == pattern.len()
}

fn matches_host(patterns: &HostPatterns, host: &str) -> bool {
    match patterns {
        HostPatterns::HashedName { salt, hash } => {
            let Ok(mut mac) = Hmac::<Sha1>::new_from_slice(salt) else {
                return false;
            };
            mac.update(host.as_bytes());
            mac.verify_slice(hash).is_ok()
        }
        HostPatterns::Patterns(patterns) => {
            let mut matched = false;
            for pattern in patterns {
                if let Some(negative) = pattern.strip_prefix('!') {
                    if glob_matches(negative, host) {
                        return false;
                    }
                } else if glob_matches(pattern, host) {
                    matched = true;
                }
            }
            matched
        }
    }
}

pub fn check_text(text: &str, host: &str, port: u16, key: &PublicKey) -> Result<KeyStatus> {
    let host = host_name(host, port);
    let (mut known, mut matched_host, mut authority) = (false, false, false);
    for (index, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        // The library parser requires single spaces, while OpenSSH also accepts tabs.
        let normalized = line.split_whitespace().collect::<Vec<_>>().join(" ");
        let entry: Entry = normalized
            .parse()
            .with_context(|| format!("Cannot parse known_hosts line {}.", index + 1))?;
        if !matches_host(entry.host_patterns(), &host) {
            continue;
        }
        let equal = entry.public_key().key_data() == key.key_data();
        match entry.marker() {
            Some(Marker::Revoked) if equal => return Ok(KeyStatus::Revoked),
            Some(Marker::Revoked) => {}
            Some(Marker::CertAuthority) => authority = true,
            None => {
                matched_host = true;
                known |= equal;
            }
        }
    }
    Ok(if known {
        KeyStatus::Known
    } else if matched_host {
        KeyStatus::Changed
    } else if authority {
        KeyStatus::CertificateAuthority
    } else {
        KeyStatus::Unknown
    })
}

pub fn check(path: &Path, host: &str, port: u16, key: &PublicKey) -> Result<KeyStatus> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => {
            return Err(error).context("Cannot read known_hosts. Host verification stopped.");
        }
    };
    check_text(&text, host, port, key)
}

/// Append only after approval of this exact fingerprint, and recheck under a lock.
pub fn remember(path: &Path, host: &str, port: u16, key: &PublicKey) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut options = OpenOptions::new();
    options.read(true).append(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.lock_exclusive()?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    match check_text(&text, host, port, key)? {
        KeyStatus::Known => return Ok(()),
        KeyStatus::Unknown => {}
        _ => {
            bail!("Host trust changed during approval. Connect again and check the host identity.")
        }
    }
    ensure!(!host.contains(char::is_whitespace), "Invalid host.");
    file.seek(SeekFrom::End(0))?;
    if !text.is_empty() && !text.ends_with('\n') {
        writeln!(file)?;
    }
    writeln!(file, "{} {}", host_name(host, port), key.to_openssh()?)?;
    file.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::{PrivateKey, ssh_key::Algorithm};

    fn key() -> PublicKey {
        PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)
            .unwrap()
            .public_key()
            .clone()
    }

    #[test]
    fn known_changed_revoked_and_rotated_keys() {
        let a = key();
        let b = key();
        let text = format!("pi.local {}\n", a.to_openssh().unwrap());
        assert_eq!(
            check_text(&text, "pi.local", 22, &a).unwrap(),
            KeyStatus::Known
        );
        assert_eq!(
            check_text(&text, "pi.local", 22, &b).unwrap(),
            KeyStatus::Changed
        );
        let rotated = format!("{text}pi.local {}\n", b.to_openssh().unwrap());
        assert_eq!(
            check_text(&rotated, "pi.local", 22, &b).unwrap(),
            KeyStatus::Known
        );
        let revoked = format!("{rotated}@revoked pi.local {}\n", b.to_openssh().unwrap());
        assert_eq!(
            check_text(&revoked, "pi.local", 22, &b).unwrap(),
            KeyStatus::Revoked
        );
    }

    #[test]
    fn supports_openssh_host_patterns_and_whitespace() {
        let key = key();
        let text = format!(
            "\t[*.local]:2222,!blocked.local\t{}\n",
            key.to_openssh().unwrap()
        );
        assert_eq!(
            check_text(&text, "pi.local", 2222, &key).unwrap(),
            KeyStatus::Known
        );
        assert_eq!(
            check_text(&text, "pi.local", 22, &key).unwrap(),
            KeyStatus::Unknown
        );
        let text = format!("*.local,!blocked.local {}\n", key.to_openssh().unwrap());
        assert_eq!(
            check_text(&text, "blocked.local", 22, &key).unwrap(),
            KeyStatus::Unknown
        );
        assert_eq!(
            check_text(&text, "PI.LOCAL", 22, &key).unwrap(),
            KeyStatus::Known
        );
    }

    #[test]
    fn accepts_existing_openssh_hashed_entry() {
        let text = "|1|O33ESRMWPVkMYIwJ1Uw+n877jTo=|nuuC5vEqXlEZ/8BXQR7m619W6Ak= ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAILIG2T/B0l0gaqj3puu510tu9N1OkQ4znY3LYuEm5zCF";
        let entry: Entry = text.parse().unwrap();
        assert_eq!(
            check_text(text, "example.com", 22, entry.public_key()).unwrap(),
            KeyStatus::Known
        );
        assert_eq!(
            check_text(text, "other.com", 22, entry.public_key()).unwrap(),
            KeyStatus::Unknown
        );
    }

    #[test]
    fn never_replaces_a_known_or_revoked_key_during_approval() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("known_hosts");
        let a = key();
        remember(&path, "pi.local", 22, &a).unwrap();
        let original = std::fs::read_to_string(&path).unwrap();
        assert!(remember(&path, "pi.local", 22, &key()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    }
}
