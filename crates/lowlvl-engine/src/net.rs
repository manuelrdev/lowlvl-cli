// SPDX-License-Identifier: Apache-2.0
//! HTTPS-only networking (rustls with aws-lc-rs + the OS trust store) for theme downloads.
//! The self-updater (`updater.rs`) builds its own client with a host allow-list.

use lowlvl_core::paths::{is_safe_theme_filename, slugify};
use lowlvl_core::theme::{MAX_THEME_BYTES, Theme};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Raw base URL of the community theme registry (`themes/` in the repo).
pub const THEME_REGISTRY_BASE: &str =
    "https://raw.githubusercontent.com/manuelrdev/lowlvl-cli/main/themes/";

/// HTTPS-only client with conservative timeouts and redirect limits.
pub fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent(concat!("lowlvl-cli/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

/// Resolve user input: a full `https://` URL, or a registry theme name.
pub fn theme_url(input: &str) -> Result<String, String> {
    let t = input.trim();
    if t.starts_with("https://") {
        if t.len() > 2048 || t.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err("invalid URL".into());
        }
        return Ok(t.to_string());
    }
    if t.contains("://") {
        return Err("only https:// URLs are allowed".into());
    }
    let slug = slugify(t.trim_end_matches(".toml"));
    Ok(format!("{THEME_REGISTRY_BASE}{slug}.toml"))
}

/// Download (≤ 64 KiB), validate as a theme, and return `(file name, source)`.
pub async fn fetch_theme(input: &str) -> Result<(String, String), String> {
    let url = theme_url(input)?;
    let resp = client()?
        .get(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("{url}: HTTP {}", resp.status()));
    }
    if resp
        .content_length()
        .is_some_and(|n| n > MAX_THEME_BYTES as u64)
    {
        return Err("theme is larger than 64 KiB".into());
    }
    let mut resp = resp;
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_THEME_BYTES {
            return Err("theme is larger than 64 KiB".into());
        }
    }
    let text = String::from_utf8(body).map_err(|_| "theme is not valid UTF-8".to_string())?;
    let (theme, _) = Theme::from_toml(&text).map_err(|e| e.to_string())?;
    let from_url = url
        .rsplit('/')
        .next()
        .unwrap_or("")
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_string();
    let name = if is_safe_theme_filename(&from_url) {
        from_url
    } else {
        format!("{}.toml", slugify(&theme.name))
    };
    Ok((name, text))
}

/// Write a theme into `dir` without overwriting (adds `-2`, `-3`, …).
pub fn save_theme(dir: &Path, file_name: &str, text: &str) -> Result<PathBuf, String> {
    if !is_safe_theme_filename(file_name) {
        return Err(format!("unsafe theme file name '{file_name}'"));
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stem = file_name.trim_end_matches(".toml");
    let path = (1..100)
        .map(|n| {
            if n == 1 {
                dir.join(file_name)
            } else {
                dir.join(format!("{stem}-{n}.toml"))
            }
        })
        .find(|p| !p.exists())
        .ok_or("too many themes with this name")?;
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Atomically replace only our own custom preset, preserving unrelated themes.
pub fn save_custom_theme(dir: &Path, theme: &Theme) -> Result<(), String> {
    let src = theme.to_toml();
    Theme::from_toml(&src).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join("custom.toml");
    if path.try_exists().map_err(|e| e.to_string())? {
        let old = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        if !matches!(Theme::from_toml(&old),Ok((t,_)) if t.name=="Custom") {
            return Err("custom.toml already contains another theme".into());
        }
    }
    let temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    std::fs::write(temp.path(), src).map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert!(theme_url("http://x/y.toml").is_err());
        assert!(theme_url("ftp://x").is_err());
        assert_eq!(
            theme_url("https://e.com/a.toml").unwrap(),
            "https://e.com/a.toml"
        );
        assert!(
            theme_url("Tokyo Night")
                .unwrap()
                .ends_with("/themes/tokyo-night.toml")
        );
        assert!(theme_url("https://e.com/a b").is_err());
    }

    #[test]
    fn saving() {
        let dir = tempfile::tempdir().unwrap();
        let a = save_theme(dir.path(), "x.toml", "name = \"x\"").unwrap();
        let b = save_theme(dir.path(), "x.toml", "name = \"x\"").unwrap();
        assert_ne!(a, b);
        assert!(b.ends_with("x-2.toml"));
        assert!(save_theme(dir.path(), "../x.toml", "").is_err());
    }

    #[tokio::test]
    async fn plain_http_is_refused_before_any_io() {
        assert!(fetch_theme("http://127.0.0.1:1/x.toml").await.is_err());
    }
}
