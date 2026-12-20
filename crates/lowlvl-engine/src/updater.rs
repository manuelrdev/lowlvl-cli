// SPDX-License-Identifier: Apache-2.0
//! Verified self-updater.
//!
//! Trust chain: a release ships `checksums.txt` and `checksums.txt.minisig`.
//! The signature is checked against the Ed25519 public key pinned in this
//! binary (authenticity), then the archive's SHA-256 is checked against the
//! signed list (integrity). Only after both pass is the new executable
//! written next to the current one and swapped in with a rename; any failure
//! rolls back. No root/Administrator rights are requested: if the install
//! location is not writable we say so and stop.

use sha2::{Digest, Sha256};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// `owner/repo` on GitHub. Placeholder until the project is published.
pub const REPO: &str = "manuelrdev/lowlvl-cli";

/// minisign public key (base64, the second line of `minisign.pub`) that
/// signs release checksums. Placeholder until the first signed release.
pub const RELEASE_PUBLIC_KEY: &str = "U0x5clqZ9iV9vIF3jprfb/PE86io0bFeRFCwfDmEUSkE5a0RWeEjqens";

pub const MAX_ASSET_BYTES: usize = 64 * 1024 * 1024;
const MAX_SMALL_BYTES: usize = 1024 * 1024;
const ALLOWED_HOSTS: &[&str] = &[
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub tag: String,
    pub notes: String,
    pub assets: Vec<Asset>,
}

/// Refuse to touch the network until the build is configured for releases.
pub fn check_configured(repo: &str, key: &str) -> Result<(), String> {
    if repo.contains('[') || key.contains('[') {
        return Err("this build has no release repository / signing key configured yet, so self-update is disabled. Download releases manually.".into());
    }
    minisign_verify::PublicKey::from_base64(key)
        .map_err(|e| format!("invalid pinned release key: {e}"))?;
    Ok(())
}

fn host_allowed(url: &reqwest::Url) -> bool {
    url.scheme() == "https" && url.host_str().is_some_and(|h| ALLOWED_HOSTS.contains(&h))
}

fn client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 || !host_allowed(attempt.url()) {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .user_agent(concat!("lowlvl-cli/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

/// The REST API answers JSON only (it rejects `application/octet-stream`
/// with HTTP 415); release asset downloads are raw bytes.
fn accept_for(url: &reqwest::Url) -> &'static str {
    if url.host_str() == Some("api.github.com") {
        "application/vnd.github+json"
    } else {
        "application/octet-stream"
    }
}

async fn download(client: &reqwest::Client, url: &str, cap: usize) -> Result<Vec<u8>, String> {
    download_with(client, url, cap, &mut |_| {}).await
}
async fn download_with(
    client: &reqwest::Client,
    url: &str,
    cap: usize,
    report: &mut (dyn FnMut(String) + Send),
) -> Result<Vec<u8>, String> {
    let parsed = reqwest::Url::parse(url).map_err(|e| e.to_string())?;
    if !host_allowed(&parsed) {
        return Err(format!("refusing to download from {url}"));
    }
    let accept = accept_for(&parsed);
    let mut resp = client
        .get(parsed)
        .header("Accept", accept)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("{url}: HTTP {}", resp.status()));
    }
    if resp.content_length().is_some_and(|n| n > cap as u64) {
        return Err(format!("{url}: larger than {cap} bytes"));
    }
    let start = std::time::Instant::now();
    let mut last = start;
    let total = resp.content_length().filter(|n| *n > 0);
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        body.extend_from_slice(&chunk);
        if last.elapsed().as_millis() >= 100 || total == Some(body.len() as u64) {
            last = std::time::Instant::now();
            let mb = body.len() as f64 / 1e6;
            let speed = mb / start.elapsed().as_secs_f64().max(0.001);
            let size = total
                .map(|n| {
                    format!(
                        " / {:.2} MB • {:.1}%",
                        n as f64 / 1e6,
                        100. * body.len() as f64 / n as f64
                    )
                })
                .unwrap_or_default();
            report(format!("Downloading  {mb:.2} MB{size} • {speed:.2} MB/s"));
        }
        if body.len() > cap {
            return Err(format!("{url}: larger than {cap} bytes"));
        }
    }
    Ok(body)
}

/// Parse the GitHub "latest release" JSON.
pub fn parse_release(json: &serde_json::Value) -> Result<Release, String> {
    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or("release has no tag")?
        .to_string();
    let version = tag.trim_start_matches('v').to_string();
    parse_version(&version).ok_or_else(|| format!("unrecognised release version '{tag}'"))?;
    let notes: String = json
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(4000)
        .collect();
    let assets = json
        .get("assets")
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    Some(Asset {
                        name: x.get("name")?.as_str()?.to_string(),
                        url: x.get("browser_download_url")?.as_str()?.to_string(),
                        size: x.get("size").and_then(|s| s.as_u64()).unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Release {
        version,
        tag,
        notes,
        assets,
    })
}

/// `1.2.3` or `1.2.3-rc.1` → comparable tuple; pre-releases sort before releases.
pub fn parse_version(v: &str) -> Option<(u64, u64, u64, bool)> {
    let (core, pre) = match v.split_once('-') {
        Some((c, _)) => (c, true),
        None => (v, false),
    };
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    let r = (it.next()??, it.next()??, it.next()??, !pre);
    it.next().is_none().then_some(r)
}

pub fn is_newer(current: &str, candidate: &str) -> bool {
    match (parse_version(current), parse_version(candidate)) {
        (Some(c), Some(n)) => n > c,
        _ => false,
    }
}

/// Release archive name for a target triple.
pub fn asset_name(version: &str, target: &str) -> String {
    let ext = if target.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    format!("lowlvl-cli-{version}-{target}.{ext}")
}

pub async fn latest_release() -> Result<Release, String> {
    check_configured(REPO, RELEASE_PUBLIC_KEY)?;
    let c = client(Duration::from_secs(30))?;
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let body = download(&c, &url, MAX_SMALL_BYTES).await?;
    let json: serde_json::Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    parse_release(&json)
}

/// What the background check remembers between launches
/// (`<cache>/update-check.json`), so repeated starts do not spend the
/// GitHub API rate limit: within the cooldown nothing is requested, and
/// after it a conditional request (`If-None-Match`) usually gets a free 304.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckCache {
    /// Unix seconds of the last request that reached GitHub.
    pub last_update_check: u64,
    pub etag: String,
    /// The last `releases/latest` JSON (capped), reused on 304 and within the cooldown.
    pub body: String,
}

pub const CHECK_CACHE_FILE: &str = "update-check.json";

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl CheckCache {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .filter(|b| b.len() <= MAX_SMALL_BYTES)
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Atomic write (temp file + rename); errors are not fatal for a cache.
    pub fn save(&self, path: &Path) {
        let Ok(json) = serde_json::to_vec(self) else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    /// Fresh enough to skip the network entirely.
    pub fn is_fresh(&self, now: u64, cooldown_hours: u32) -> bool {
        !self.body.is_empty()
            && now >= self.last_update_check
            && now - self.last_update_check < u64::from(cooldown_hours) * 3600
    }
}

/// Background release check: cooldown, ETag and a short timeout.
/// `force` (Help ▸ Check for Updates) ignores the cooldown.
pub async fn latest_release_cached(
    cache_path: Option<&Path>,
    cooldown_hours: u32,
    timeout: Duration,
    force: bool,
) -> Result<Release, String> {
    check_configured(REPO, RELEASE_PUBLIC_KEY)?;
    let now = now_secs();
    let mut cache = cache_path.map(CheckCache::load).unwrap_or_default();
    if !force && cache.is_fresh(now, cooldown_hours) {
        let json: serde_json::Value =
            serde_json::from_str(&cache.body).map_err(|e| e.to_string())?;
        return parse_release(&json);
    }
    let c = client(timeout)?;
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let mut req = c
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if !cache.etag.is_empty() && !cache.body.is_empty() {
        req = req.header("If-None-Match", cache.etag.as_str());
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    let status = resp.status();
    if status == reqwest::StatusCode::NOT_MODIFIED {
        cache.last_update_check = now;
    } else if status.is_success() {
        let etag = resp
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string();
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        if bytes.len() > MAX_SMALL_BYTES {
            return Err("release metadata is too large".into());
        }
        cache = CheckCache {
            last_update_check: now,
            etag,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        };
    } else {
        return Err(format!("{url}: HTTP {status}"));
    }
    let json: serde_json::Value = serde_json::from_str(&cache.body).map_err(|e| e.to_string())?;
    let rel = parse_release(&json)?;
    if let Some(p) = cache_path {
        cache.save(p);
    }
    Ok(rel)
}

/// Verify `checksums` with the pinned key and return the SHA-256 for `asset`.
pub fn verified_checksum(
    key_b64: &str,
    checksums: &[u8],
    minisig: &str,
    asset: &str,
) -> Result<[u8; 32], String> {
    let pk = minisign_verify::PublicKey::from_base64(key_b64)
        .map_err(|e| format!("release key: {e}"))?;
    let sig =
        minisign_verify::Signature::decode(minisig).map_err(|e| format!("signature file: {e}"))?;
    pk.verify(checksums, &sig, false).map_err(|_| {
        "SIGNATURE CHECK FAILED: checksums.txt was not signed by the lowlvl-cli release key"
            .to_string()
    })?;
    let text = std::str::from_utf8(checksums).map_err(|_| "checksums.txt is not UTF-8")?;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(hash), Some(name)) = (parts.next(), parts.next())
            && name.trim_start_matches('*') == asset
        {
            return parse_sha256(hash).ok_or_else(|| format!("malformed checksum for {asset}"));
        }
    }
    Err(format!("{asset} is not listed in checksums.txt"))
}

fn parse_sha256(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

fn binary_name() -> String {
    format!("lowlvl-cli{}", std::env::consts::EXE_SUFFIX)
}

/// Pull the executable out of a release archive (by file name only, so a
/// malicious path inside the archive can never write elsewhere).
pub fn extract_binary(archive: &[u8], asset: &str) -> Result<Vec<u8>, String> {
    let want = binary_name();
    let mut out = Vec::new();
    if asset.ends_with(".zip") {
        let mut z =
            zip::ZipArchive::new(std::io::Cursor::new(archive)).map_err(|e| e.to_string())?;
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(|e| e.to_string())?;
            let name = f
                .name()
                .unwrap_or_default()
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("")
                .to_string();
            if f.is_file() && name == want {
                f.by_ref()
                    .take(MAX_ASSET_BYTES as u64 + 1)
                    .read_to_end(&mut out)
                    .map_err(|e| e.to_string())?;
                break;
            }
        }
    } else {
        let gz = flate2::read::GzDecoder::new(archive);
        let mut t = tar::Archive::new(gz);
        for entry in t.entries().map_err(|e| e.to_string())? {
            let mut e = entry.map_err(|e| e.to_string())?;
            let path = e.path().map_err(|e| e.to_string())?;
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if e.header().entry_type().is_file() && name == want {
                e.by_ref()
                    .take(MAX_ASSET_BYTES as u64 + 1)
                    .read_to_end(&mut out)
                    .map_err(|e| e.to_string())?;
                break;
            }
        }
    }
    if out.is_empty() {
        return Err(format!("{want} not found in {asset}"));
    }
    if out.len() > MAX_ASSET_BYTES {
        return Err("executable too large".into());
    }
    Ok(out)
}

fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let name = exe
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(binary_name);
    if cfg!(windows) {
        exe.with_file_name(format!("{name}.{suffix}"))
    } else {
        exe.with_file_name(format!(".{name}.{suffix}"))
    }
}

/// Replace `exe` with `new_bytes`: write `.name.new`, rename `exe` → `.name.old`,
/// rename new → `exe`. Restores the original on any failure.
pub fn swap_in(exe: &Path, new_bytes: &[u8]) -> Result<(), String> {
    let new = sibling(exe, "new");
    let old = sibling(exe, "old");
    let explain = |e: std::io::Error| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            format!(
                "{} is not writable (installed by a package manager or in a system folder?) — update with the tool you installed it with",
                exe.parent().unwrap_or(exe).display()
            )
        } else {
            e.to_string()
        }
    };
    std::fs::write(&new, new_bytes).map_err(explain)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Err(e) = std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)) {
            let _ = std::fs::remove_file(&new);
            return Err(e.to_string());
        }
    }
    let _ = std::fs::remove_file(&old);
    #[cfg(unix)]
    if let Err(e) = std::fs::hard_link(exe, &old) {
        let _ = std::fs::remove_file(&new);
        return Err(explain(e));
    }
    #[cfg(not(unix))]
    if let Err(e) = std::fs::rename(exe, &old) {
        let _ = std::fs::remove_file(&new);
        return Err(explain(e));
    }
    if let Err(e) = std::fs::rename(&new, exe) {
        let _ = std::fs::rename(&old, exe); // roll back
        let _ = std::fs::remove_file(&new);
        return Err(explain(e));
    }
    Ok(())
}

/// Remove the previous executable left by an update (call at startup;
/// on Windows it cannot be deleted while the old process still runs).
pub fn cleanup_previous(exe: &Path) {
    let _ = std::fs::remove_file(sibling(exe, "old"));
    let _ = std::fs::remove_file(sibling(exe, "new"));
}

/// Download, verify and install `release` over the running executable.
pub async fn install(release: &Release, target: &str, exe: &Path) -> Result<String, String> {
    install_with_progress(release, target, exe, |_| {}).await
}
pub async fn install_with_progress(
    release: &Release,
    target: &str,
    exe: &Path,
    mut report: impl FnMut(String) + Send,
) -> Result<String, String> {
    report("Checking release signature…".into());
    check_configured(REPO, RELEASE_PUBLIC_KEY)?;
    let name = asset_name(&release.version, target);
    let find = |n: &str| release.assets.iter().find(|a| a.name == n).cloned();
    let asset = find(&name)
        .ok_or_else(|| format!("release {} has no build for {target} ({name})", release.tag))?;
    let sums = find("checksums.txt").ok_or("release has no checksums.txt")?;
    let sig = find("checksums.txt.minisig")
        .ok_or("release has no checksums.txt.minisig — refusing unsigned update")?;
    if asset.size > MAX_ASSET_BYTES as u64 {
        return Err("release archive is larger than 64 MiB".into());
    }
    let small = client(Duration::from_secs(30))?;
    let sums_bytes = download(&small, &sums.url, MAX_SMALL_BYTES).await?;
    let sig_text = String::from_utf8(download(&small, &sig.url, 64 * 1024).await?)
        .map_err(|_| "signature is not UTF-8")?;
    let expected = verified_checksum(RELEASE_PUBLIC_KEY, &sums_bytes, &sig_text, &name)?;
    let big = client(Duration::from_secs(600))?;
    report(format!("Downloading {name}…"));
    let archive = download_with(&big, &asset.url, MAX_ASSET_BYTES, &mut report).await?;
    report("Verifying SHA-256…".into());
    if sha256(&archive) != expected {
        return Err(format!(
            "SHA-256 MISMATCH for {name}: download corrupted or tampered with; nothing was changed"
        ));
    }
    let bin = extract_binary(&archive, &name)?;
    report("Installing verified executable…".into());
    swap_in(exe, &bin)?;
    Ok(release.version.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Test vector from the minisign-verify README (signature over b"test").
    const PK: &str = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
    const SIG: &str = "untrusted comment: signature from minisign secret key
RUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=
trusted comment: timestamp:1633700835\tfile:test\tprehashed
wLMDjy9FLAuxZ3q4NlEvkgtyhrr0gtTu6KC4KBJdITbbOeAi1zBIYo0v4iTgt8jJpIidRJnp94ABQkJAgAooBQ==";

    #[test]
    fn signature_is_required_and_checked() {
        // The vector signs "test", which is not a checksum list: verification
        // passes, then the asset lookup fails — proving the order of checks.
        let err = verified_checksum(PK, b"test", SIG, "x.tar.gz").unwrap_err();
        assert!(err.contains("not listed"), "{err}");
        // Tampered content must fail the signature check.
        let err = verified_checksum(PK, b"tesT", SIG, "x.tar.gz").unwrap_err();
        assert!(err.contains("SIGNATURE CHECK FAILED"), "{err}");
        // Garbage signature is rejected.
        assert!(verified_checksum(PK, b"test", "nonsense", "x").is_err());
    }

    #[test]
    fn post_quantum_minisign2_signature() {
        // Real minisign 2.0.1 SLH-DSA signature over a checksums.txt, made with
        // a throwaway key (testdata/), like the release workflow produces.
        let pk = include_str!("testdata/pq-test.pub").trim();
        let sums = include_bytes!("testdata/pq-checksums.txt");
        let sig = include_str!("testdata/pq-checksums.txt.minisig");
        assert!(check_configured("me/lowlvl-cli", pk).is_ok());
        let got = verified_checksum(
            pk,
            sums,
            sig,
            "lowlvl-cli-1.0.0-aarch64-apple-darwin.tar.gz",
        )
        .unwrap();
        assert_eq!(got, sha256(b"mac"));
        let err = verified_checksum(
            pk,
            sums,
            sig,
            "lowlvl-cli-1.0.0-x86_64-unknown-linux-musl.tar.gz",
        )
        .unwrap_err();
        assert!(err.contains("not listed"), "{err}");
        let mut tampered = sums.to_vec();
        tampered[0] ^= 1;
        let err = verified_checksum(pk, &tampered, sig, "x").unwrap_err();
        assert!(err.contains("SIGNATURE CHECK FAILED"), "{err}");
        // A different key (the Ed25519 vector) must not accept it either.
        assert!(verified_checksum(PK, sums, sig, "x").is_err());
    }

    #[test]
    fn pinned_release_key_is_valid() {
        if !RELEASE_PUBLIC_KEY.contains('[') {
            assert!(minisign_verify::PublicKey::from_base64(RELEASE_PUBLIC_KEY).is_ok());
        }
    }

    #[test]
    fn check_cache_cooldown_and_round_trip() {
        let dir = std::env::temp_dir().join(format!("lowlvl-upd-{}", std::process::id()));
        let path = dir.join(CHECK_CACHE_FILE);
        assert_eq!(CheckCache::load(&path), CheckCache::default());
        let c = CheckCache {
            last_update_check: 10_000,
            etag: "W/\"abc\"".into(),
            body: r#"{"tag_name":"v9.9.9","body":"","assets":[]}"#.into(),
        };
        c.save(&path);
        assert_eq!(CheckCache::load(&path), c);
        assert!(c.is_fresh(10_000 + 6 * 3600 - 1, 6));
        assert!(!c.is_fresh(10_000 + 6 * 3600, 6));
        assert!(!c.is_fresh(9_000, 6), "clock went backwards: re-check");
        assert!(!CheckCache::default().is_fresh(0, 6));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn accept_header_matches_endpoint() {
        let api = reqwest::Url::parse("https://api.github.com/repos/o/r/releases/latest").unwrap();
        assert_eq!(accept_for(&api), "application/vnd.github+json");
        let asset =
            reqwest::Url::parse("https://github.com/o/r/releases/download/v1/x.tar.gz").unwrap();
        assert_eq!(accept_for(&asset), "application/octet-stream");
    }

    #[test]
    fn placeholders_disable_updates() {
        assert!(check_configured("[owner]/lowlvl-cli", PK).is_err());
        assert!(check_configured("me/lowlvl-cli", "[key]").is_err());
        assert!(check_configured("me/lowlvl-cli", PK).is_ok());
        assert!(check_configured("me/lowlvl-cli", "not-a-key").is_err());
    }

    #[test]
    fn versions() {
        assert!(is_newer("0.1.0", "0.1.1"));
        assert!(is_newer("0.9.9", "1.0.0"));
        assert!(is_newer("1.0.0-rc.1", "1.0.0"));
        assert!(!is_newer("1.0.0", "1.0.0-rc.2"));
        assert!(!is_newer("1.0.0", "1.0.0"));
        assert!(!is_newer("1.0.0", "garbage"));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(
            asset_name("1.2.3", "x86_64-pc-windows-msvc"),
            "lowlvl-cli-1.2.3-x86_64-pc-windows-msvc.zip"
        );
        assert_eq!(
            asset_name("1.2.3", "aarch64-apple-darwin"),
            "lowlvl-cli-1.2.3-aarch64-apple-darwin.tar.gz"
        );
    }

    #[test]
    fn release_json() {
        let j = serde_json::json!({
            "tag_name": "v1.4.0", "body": "notes",
            "assets": [{"name": "checksums.txt", "browser_download_url": "https://github.com/o/r/releases/download/v1.4.0/checksums.txt", "size": 300}]
        });
        let r = parse_release(&j).unwrap();
        assert_eq!(r.version, "1.4.0");
        assert_eq!(r.assets.len(), 1);
        assert!(parse_release(&serde_json::json!({"tag_name": "nightly"})).is_err());
    }

    #[test]
    fn hosts_are_restricted() {
        assert!(host_allowed(
            &reqwest::Url::parse("https://objects.githubusercontent.com/x").unwrap()
        ));
        assert!(!host_allowed(
            &reqwest::Url::parse("http://github.com/x").unwrap()
        ));
        assert!(!host_allowed(
            &reqwest::Url::parse("https://evil.example/x").unwrap()
        ));
    }

    #[test]
    fn checksum_parsing() {
        let h = sha256(b"abc");
        let hex: String = h.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(parse_sha256(&hex), Some(h));
        assert_eq!(parse_sha256("zz"), None);
    }

    #[test]
    fn extracts_only_the_binary_from_tar_gz_and_zip() {
        use std::io::Write as _;
        let bin = binary_name();
        // tar.gz with a decoy path-traversal entry
        let mut tar_buf = Vec::new();
        {
            let gz = flate2::write::GzEncoder::new(&mut tar_buf, flate2::Compression::fast());
            let mut b = tar::Builder::new(gz);
            for (name, data) in [
                ("README.md", &b"readme"[..]),
                (&*format!("lowlvl-cli-1.0.0/{bin}"), &b"NEWBINARY"[..]),
            ] {
                let mut h = tar::Header::new_gnu();
                h.set_size(data.len() as u64);
                h.set_mode(0o755);
                h.set_cksum();
                b.append_data(&mut h, name, data).unwrap();
            }
            b.into_inner().unwrap().finish().unwrap();
        }
        assert_eq!(extract_binary(&tar_buf, "x.tar.gz").unwrap(), b"NEWBINARY");
        // zip
        let mut zbuf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut zbuf);
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("../../evil", o).unwrap();
            z.write_all(b"evil").unwrap();
            z.start_file(format!("dir/{bin}"), o).unwrap();
            z.write_all(b"ZIPBIN").unwrap();
            z.finish().unwrap();
        }
        assert_eq!(extract_binary(zbuf.get_ref(), "x.zip").unwrap(), b"ZIPBIN");
        assert!(extract_binary(b"not an archive", "x.zip").is_err());
    }

    #[test]
    fn swap_and_cleanup() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join(binary_name());
        std::fs::write(&exe, b"OLD").unwrap();
        swap_in(&exe, b"NEW").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"NEW");
        assert_eq!(std::fs::read(sibling(&exe, "old")).unwrap(), b"OLD");
        cleanup_previous(&exe);
        assert!(!sibling(&exe, "old").exists());
        // missing exe → error, nothing left behind
        let gone = d.path().join("nope");
        assert!(swap_in(&gone, b"X").is_err());
        assert!(!sibling(&gone, "new").exists());
    }
}
