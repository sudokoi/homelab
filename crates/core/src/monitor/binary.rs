use std::{path::Path, time::Duration};

use anyhow::{Context, Result, ensure};
use tokio::{io::AsyncReadExt, sync::OnceCell};

use crate::controller::digest;

const LIMIT: usize = 32 * 1024 * 1024;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const TARGET: &str = "aarch64-unknown-linux-musl";

// Only controllers running from this checkout's Cargo output may use local files.
// Never search the current directory, PATH or a downloaded controller's siblings.
fn local_build(exe: &Path, target: &Path) -> bool {
    let Ok(relative) = exe.strip_prefix(target) else {
        return false;
    };
    let Some(profile) = relative.parent() else {
        return false;
    };
    matches!(
        profile.file_name().and_then(|v| v.to_str()),
        Some("debug" | "release")
    ) && profile.components().count() <= 2
}

async fn local(target: &Path) -> Result<Vec<u8>> {
    let mut candidates = vec![target.join(TARGET).join("release/homelab-monitor")];
    if cfg!(all(target_arch = "aarch64", target_os = "linux")) {
        candidates.push(target.join("release/homelab-monitor"));
    }
    for path in candidates {
        if !tokio::fs::try_exists(&path).await? {
            continue;
        }
        let mut bytes = Vec::new();
        tokio::fs::File::open(&path)
            .await?
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .await?;
        validate(&bytes)?;
        return Ok(bytes);
    }
    anyhow::bail!(
        "Build the ARM64 Pi monitor first. See docs/pi-monitor.md for the cross-build command, then retry."
    )
}

fn validate(bytes: &[u8]) -> Result<()> {
    ensure!(
        (64..=LIMIT).contains(&bytes.len())
            && bytes.starts_with(b"\x7fELF\x02\x01")
            && matches!(bytes[16..20], [2 | 3, 0, 183, 0]),
        "Expected an ARM64 Linux monitor executable up to 32 MiB."
    );
    Ok(())
}

fn checksum<'a>(manifest: &'a str, name: &str) -> Result<&'a str> {
    let mut entries = manifest.lines().filter_map(|line| {
        let (hash, file) = line.split_once("  ")?;
        (file == name).then_some(hash)
    });
    let hash = entries
        .next()
        .context("The matching monitor is missing from SHA256SUMS.")?;
    ensure!(
        entries.next().is_none() && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid or duplicate monitor checksum."
    );
    Ok(hash)
}

async fn download(client: &reqwest::Client, file: &str, limit: usize) -> Result<Vec<u8>> {
    let url = format!("https://github.com/sudokoi/homelab/releases/download/v{VERSION}/{file}");
    let mut response = client.get(url).send().await?.error_for_status()?;
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            chunk.len() <= limit - data.len(),
            "Release asset exceeds its size limit."
        );
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

async fn published() -> Result<Vec<u8>> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(45))
        .build()?;
    let name = format!("homelab-monitor-{VERSION}-{TARGET}");
    let manifest = download(&client, "SHA256SUMS", 64 * 1024).await?;
    let expected = checksum(std::str::from_utf8(&manifest)?, &name)?;
    let bytes = download(&client, &name, LIMIT).await?;
    verify(&bytes, expected)?;
    Ok(bytes)
}

fn verify(bytes: &[u8], expected: &str) -> Result<()> {
    ensure!(
        digest(bytes).eq_ignore_ascii_case(expected),
        "Monitor SHA-256 mismatch."
    );
    validate(bytes)
}

pub(super) async fn load() -> Result<Vec<u8>> {
    let target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .join("target");
    if local_build(&std::env::current_exe()?, &target) {
        return local(&target).await;
    }
    // Share the verified release across review, confirmation and credential retries.
    // A failed download never populates the cache.
    static RELEASE: OnceCell<Vec<u8>> = OnceCell::const_new();
    RELEASE
        .get_or_try_init(published)
        .await
        .cloned()
        .map_err(|e| {
            anyhow::anyhow!("Cannot obtain Pi monitor v{VERSION} from GitHub Releases: {e}")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_controllers_ignore_local_artifacts() {
        let target = Path::new("/checkout/target");
        assert!(local_build(
            Path::new("/checkout/target/debug/homelab"),
            target
        ));
        assert!(local_build(
            Path::new("/checkout/target/aarch64-apple-darwin/release/homelab"),
            target
        ));
        assert!(!local_build(Path::new("/usr/local/bin/homelab"), target));
        assert!(!local_build(
            Path::new("/other/target/debug/homelab"),
            target
        ));
    }

    #[test]
    fn requires_one_exact_checksum_entry() {
        let hash = digest(b"monitor");
        let line = format!("{hash}  monitor\n");
        assert_eq!(checksum(&line, "monitor").unwrap(), hash);
        assert!(checksum(&line.repeat(2), "monitor").is_err());
        assert!(checksum(&line, "mon").is_err());
        assert!(checksum("bad  monitor", "monitor").is_err());
    }

    #[tokio::test]
    async fn local_review_reads_the_current_arm_binary_and_rejects_wrong_architecture() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(TARGET).join("release/homelab-monitor");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut bytes = [0u8; 64];
        bytes[..6].copy_from_slice(b"\x7fELF\x02\x01");
        bytes[16..20].copy_from_slice(&[2, 0, 183, 0]);
        let hash = digest(&bytes);
        verify(&bytes, &hash).unwrap();
        bytes[63] ^= 1;
        assert!(verify(&bytes, &hash).is_err());
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(local(dir.path()).await.unwrap(), bytes);
        bytes[18] = 62;
        std::fs::write(&path, bytes).unwrap();
        assert!(local(dir.path()).await.is_err());
    }
}
