use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

pub const REPO_SLUG: &str = "HrithikkShinde/streamer-kit-plus";
const RELEASES_API_URL: &str =
    "https://api.github.com/repos/HrithikkShinde/streamer-kit-plus/releases?per_page=15";
const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/HrithikkShinde/streamer-kit-plus/releases/download/";
const MIN_INSTALLER_BYTES: u64 = 1_000_000;
const MAX_INSTALLER_BYTES: u64 = 250 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppVersionInfo {
    pub current_version: String,
    pub current_build_tag: String,
    pub current_build_number: Option<u64>,
    pub repo_slug: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseEntry {
    pub tag_name: String,
    pub name: String,
    pub published_at: String,
    pub notes: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size_bytes: u64,
    #[serde(default)]
    pub asset_sha256: Option<String>,
    pub build_number: Option<u64>,
    pub is_current: bool,
    pub is_newer: bool,
    pub is_older: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current: AppVersionInfo,
    pub update_available: bool,
    pub latest: Option<ReleaseEntry>,
    pub releases: Vec<ReleaseEntry>,
    pub checked_at: String,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    draft: bool,
    published_at: Option<String>,
    assets: Vec<GitHubAsset>,
}

pub fn current_version_info() -> AppVersionInfo {
    let ver = env!("CARGO_PKG_VERSION").to_string();
    let tag = option_env!("STREAMER_KIT_BUILD_TAG")
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("v{ver}-local"));
    let build_num = option_env!("STREAMER_KIT_BUILD_NUM")
        .and_then(|s| s.trim().parse::<u64>().ok())
        .or_else(|| parse_build_number(&tag));
    AppVersionInfo {
        current_version: ver,
        current_build_tag: tag,
        current_build_number: build_num,
        repo_slug: REPO_SLUG.to_string(),
    }
}

pub fn parse_build_number(tag: &str) -> Option<u64> {
    let low = tag.trim().to_ascii_lowercase();
    if let Some(idx) = low.rfind("build.") {
        let digits: String = low[idx + 6..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if !digits.is_empty() {
            return digits.parse::<u64>().ok();
        }
    }
    if let Some(idx) = low.rfind("build-") {
        let digits: String = low[idx + 6..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if !digits.is_empty() {
            return digits.parse::<u64>().ok();
        }
    }
    None
}

pub fn parse_semver_tuple(tag: &str) -> Option<(u64, u64, u64)> {
    let trimmed = tag.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Returns `Some(Ordering)` comparing candidate release against current running app.
pub fn compare_release_to_current(
    candidate_tag: &str,
    candidate_build: Option<u64>,
    current: &AppVersionInfo,
) -> std::cmp::Ordering {
    if candidate_tag.eq_ignore_ascii_case(&current.current_build_tag) {
        return std::cmp::Ordering::Equal;
    }
    let cand_sv = parse_semver_tuple(candidate_tag);
    let cur_sv = parse_semver_tuple(&current.current_version);
    if let (Some(cs), Some(rs)) = (cand_sv, cur_sv) {
        if cs != rs {
            return cs.cmp(&rs);
        }
    }
    if let (Some(cb), Some(rb)) = (candidate_build, current.current_build_number) {
        return cb.cmp(&rb);
    }
    if candidate_build.is_some() && current.current_build_number.is_none() {
        // Local dev/unnumbered build vs CI numbered build: treat numbered release as newer unless tags match
        return std::cmp::Ordering::Greater;
    }
    std::cmp::Ordering::Less
}

pub fn is_valid_installer_filename(name: &str) -> bool {
    let n = name.trim();
    if n.len() < 12 || n.len() > 120 {
        return false;
    }
    if n.contains('/') || n.contains('\\') || n.contains("..") {
        return false;
    }
    let low = n.to_ascii_lowercase();
    if !low.starts_with("streamerkit-setup-") || !low.ends_with(".exe") {
        return false;
    }
    n.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

pub fn is_trusted_release_download_url(url: &str) -> bool {
    let u = url.trim();
    if u.len() <= ALLOWED_DOWNLOAD_PREFIX.len()
        || !u[..ALLOWED_DOWNLOAD_PREFIX.len()].eq_ignore_ascii_case(ALLOWED_DOWNLOAD_PREFIX)
    {
        return false;
    }
    if u.contains('@') || u.contains("..") || u.contains('?') || u.contains('#') {
        return false;
    }
    let rest = &u[ALLOWED_DOWNLOAD_PREFIX.len()..];
    let Some(last_slash) = rest.rfind('/') else {
        return false;
    };
    let tag_part = &rest[..last_slash];
    let file_part = &rest[last_slash + 1..];
    if tag_part.is_empty() || tag_part.contains('/') {
        return false;
    }
    is_valid_installer_filename(file_part)
}

fn is_trusted_redirect_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "github.com"
        || h == "objects.githubusercontent.com"
        || h == "release-assets.githubusercontent.com"
        || h == "github-releases.githubusercontent.com"
}

/// Normalizes GitHub release titles (including legacy titles truncated by an unquoted YAML `#`)
/// into a concise desktop version label such as `v0.1.0 (Build 8)`.
pub fn format_release_display_name(
    raw_name: Option<&str>,
    tag_name: &str,
    build_number: Option<u64>,
) -> String {
    if let Some((maj, min, pat)) = parse_semver_tuple(tag_name) {
        return match build_number {
            Some(b) => format!("v{maj}.{min}.{pat} (Build {b})"),
            None => format!("v{maj}.{min}.{pat}"),
        };
    }
    let cleaned = raw_name.unwrap_or("").trim();
    if !cleaned.is_empty() && !cleaned.ends_with("(Build") && !cleaned.ends_with('(') {
        cleaned.to_string()
    } else {
        tag_name.trim().to_string()
    }
}

/// Parses a GitHub release asset digest (`"sha256:<64-hex>"` or raw 64-hex) into lowercase 64-char hex.
pub fn parse_sha256_digest(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    let hex_part = s
        .strip_prefix("sha256:")
        .or_else(|| s.strip_prefix("SHA256:"))
        .unwrap_or(s)
        .trim();
    if hex_part.len() == 64 && hex_part.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(hex_part.to_ascii_lowercase())
    } else {
        None
    }
}

/// Compact pure-Rust streaming FIPS-180-4 SHA-256 hasher (zero extra dependencies).
struct Sha256Hasher {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256Hasher {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
                0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(h: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.h, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.h, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            Self::compress(&mut self.h, &block);
            self.buf = [0u8; 64];
            self.buf_len = 0;
        } else {
            for b in &mut self.buf[self.buf_len..56] {
                *b = 0;
            }
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.h, &block);

        let mut out = String::with_capacity(64);
        for word in self.h {
            out.push_str(&format!("{word:08x}"));
        }
        out
    }
}

fn resolve_update_staging_dir() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let trimmed = local_app_data.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("StreamerKit").join("Updates");
        }
    }
    std::env::temp_dir().join("StreamerKitUpdates")
}

fn prune_stale_installers(update_dir: &std::path::Path) {
    if let Ok(entries) = std::fs::read_dir(update_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                let low = name.to_ascii_lowercase();
                if low.starts_with("streamerkit-setup-")
                    && (low.ends_with(".exe") || low.ends_with(".exe.part"))
                {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    }
}

pub async fn check_github_releases() -> Result<UpdateCheckResult, String> {
    let current = current_version_info();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(format!("StreamerKit/{}", current.current_version))
        .build()
        .map_err(|e| format!("Failed to initialize update HTTP client: {e}"))?;

    let resp = client
        .get(RELEASES_API_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub Releases: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub Releases returned HTTP {}", resp.status()));
    }

    let raw_releases: Vec<GitHubRelease> = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse GitHub Releases response: {e}"))?;

    let mut releases: Vec<ReleaseEntry> = Vec::new();
    for rel in raw_releases {
        if rel.draft {
            continue;
        }
        // Skip legacy rolling tag ("latest-build") so only real versioned builds appear in update/rollback history
        if rel.tag_name.trim().eq_ignore_ascii_case("latest-build") {
            continue;
        }
        let installer_asset = rel.assets.into_iter().find(|a| {
            is_valid_installer_filename(&a.name)
                && is_trusted_release_download_url(&a.browser_download_url)
        });
        let Some(asset) = installer_asset else {
            continue;
        };

        let build_number = parse_build_number(&rel.tag_name);
        let ord = compare_release_to_current(&rel.tag_name, build_number, &current);
        let is_current = ord == std::cmp::Ordering::Equal;
        let is_newer = ord == std::cmp::Ordering::Greater;
        let is_older = ord == std::cmp::Ordering::Less;

        let display_name =
            format_release_display_name(rel.name.as_deref(), &rel.tag_name, build_number);

        let asset_sha256 = parse_sha256_digest(asset.digest.as_deref());
        releases.push(ReleaseEntry {
            tag_name: rel.tag_name,
            name: display_name,
            published_at: rel.published_at.unwrap_or_default(),
            notes: rel.body.unwrap_or_default().trim().to_string(),
            asset_name: asset.name,
            asset_url: asset.browser_download_url,
            asset_size_bytes: asset.size,
            asset_sha256,
            build_number,
            is_current,
            is_newer,
            is_older,
        });
    }

    // Sort newest release first (highest semver, then build number, then publish date)
    releases.sort_by(|a, b| {
        parse_semver_tuple(&b.tag_name)
            .cmp(&parse_semver_tuple(&a.tag_name))
            .then_with(|| b.build_number.cmp(&a.build_number))
            .then_with(|| b.published_at.cmp(&a.published_at))
    });

    let latest = releases.first().cloned();
    let update_available = latest.as_ref().map(|r| r.is_newer).unwrap_or(false);

    Ok(UpdateCheckResult {
        current,
        update_available,
        latest,
        releases,
        checked_at: Utc::now().to_rfc3339(),
    })
}

pub async fn download_and_launch_installer(
    asset_url: &str,
    asset_name: &str,
    tag_name: &str,
    expected_sha256: Option<&str>,
) -> Result<String, String> {
    if !is_valid_installer_filename(asset_name) {
        return Err("Refused update: invalid installer filename.".into());
    }
    if !is_trusted_release_download_url(asset_url) {
        return Err("Refused update: untrusted release download URL.".into());
    }
    let normalized_expected_sha = match expected_sha256.filter(|s| !s.trim().is_empty()) {
        Some(raw) => match parse_sha256_digest(Some(raw)) {
            Some(valid) => Some(valid),
            None => {
                return Err(
                    "Refused update: invalid SHA-256 digest format provided for installer.".into(),
                )
            }
        },
        None => None,
    };

    let safe_tag: String = tag_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .take(40)
        .collect::<String>()
        .replace("..", "");
    let unique_name = if safe_tag.is_empty()
        || !is_valid_installer_filename(&format!("StreamerKit-Setup-{safe_tag}.exe"))
    {
        asset_name.to_string()
    } else {
        format!("StreamerKit-Setup-{safe_tag}.exe")
    };

    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("Too many redirects while downloading update");
        }
        let url = attempt.url();
        let is_https = url.scheme() == "https";
        let trusted = url
            .host_str()
            .map(is_trusted_redirect_host)
            .unwrap_or(false);
        if is_https && trusted {
            attempt.follow()
        } else {
            attempt.error("Blocked redirect to untrusted host")
        }
    });

    let client = reqwest::Client::builder()
        .redirect(policy)
        .timeout(Duration::from_secs(180))
        .user_agent(format!("StreamerKit/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("Failed to create download client: {e}"))?;

    let mut resp = client
        .get(asset_url)
        .send()
        .await
        .map_err(|e| format!("Failed to download installer: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Installer download failed with HTTP {}",
            resp.status()
        ));
    }

    if let Some(len) = resp.content_length() {
        if len > MAX_INSTALLER_BYTES {
            return Err(format!(
                "Refused update: installer size ({len} bytes) exceeds 250 MB safety limit."
            ));
        }
    }

    let update_dir = resolve_update_staging_dir();
    std::fs::create_dir_all(&update_dir)
        .map_err(|e| format!("Could not prepare update folder: {e}"))?;
    prune_stale_installers(&update_dir);

    let final_path: PathBuf = update_dir.join(&unique_name);
    let part_path: PathBuf = update_dir.join(format!("{unique_name}.part"));

    {
        use std::io::Write;
        let mut part_file = std::fs::File::create(&part_path)
            .map_err(|e| format!("Could not create staged installer file: {e}"))?;
        let mut hasher = Sha256Hasher::new();
        let mut total_written: u64 = 0;
        let mut header_bytes = [0u8; 2];
        let mut header_filled: usize = 0;

        loop {
            let chunk = match resp.chunk().await {
                Ok(Some(c)) => c,
                Ok(None) => break,
                Err(e) => {
                    drop(part_file);
                    let _ = std::fs::remove_file(&part_path);
                    return Err(format!("Interrupted while streaming installer bytes: {e}"));
                }
            };
            if chunk.is_empty() {
                continue;
            }
            if header_filled < 2 {
                let need = (2 - header_filled).min(chunk.len());
                header_bytes[header_filled..header_filled + need].copy_from_slice(&chunk[..need]);
                header_filled += need;
                if header_filled == 2 && (header_bytes[0] != b'M' || header_bytes[1] != b'Z') {
                    drop(part_file);
                    let _ = std::fs::remove_file(&part_path);
                    return Err("Downloaded file is not a valid Windows executable.".into());
                }
            }
            total_written = total_written.saturating_add(chunk.len() as u64);
            if total_written > MAX_INSTALLER_BYTES {
                drop(part_file);
                let _ = std::fs::remove_file(&part_path);
                return Err(
                    "Refused update: downloaded installer exceeds 250 MB safety limit.".into(),
                );
            }
            hasher.update(&chunk);
            if let Err(e) = part_file.write_all(&chunk) {
                drop(part_file);
                let _ = std::fs::remove_file(&part_path);
                return Err(format!("Could not write installer to disk: {e}"));
            }
        }

        if let Err(e) = part_file.sync_all() {
            drop(part_file);
            let _ = std::fs::remove_file(&part_path);
            return Err(format!("Could not flush installer to disk: {e}"));
        }
        drop(part_file);

        if total_written < MIN_INSTALLER_BYTES {
            let _ = std::fs::remove_file(&part_path);
            return Err(format!(
                "Downloaded installer looks incomplete ({total_written} bytes)."
            ));
        }
        if header_filled < 2 || header_bytes[0] != b'M' || header_bytes[1] != b'Z' {
            let _ = std::fs::remove_file(&part_path);
            return Err("Downloaded file is not a valid Windows executable.".into());
        }

        let computed_sha256 = hasher.finalize_hex();
        if let Some(expected) = normalized_expected_sha {
            if computed_sha256 != expected {
                let _ = std::fs::remove_file(&part_path);
                return Err(format!(
                    "Refused update: SHA-256 checksum mismatch (expected {}, got {}).",
                    &expected[..12],
                    &computed_sha256[..12]
                ));
            }
        }
    }

    if final_path.exists() {
        let _ = std::fs::remove_file(&final_path);
    }
    if let Err(e) = std::fs::rename(&part_path, &final_path) {
        let _ = std::fs::remove_file(&part_path);
        return Err(format!("Could not finalize downloaded installer: {e}"));
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        // Inno Setup uses PrivilegesRequired=admin, so direct CreateProcessW fails with ERROR_ELEVATION_REQUIRED (740)
        // when Streamer Kit runs normally. Launch via ShellExecute (Start-Process -Verb RunAs) with path passed in env var.
        let installer_path = final_path.clone();
        let launch_res = tokio::task::spawn_blocking(move || {
            Command::new("powershell.exe")
                .env("STREAMER_KIT_INSTALLER_PATH", &installer_path)
                .args([
                    "-NoProfile",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    "$ErrorActionPreference='Stop'; Start-Process -FilePath $env:STREAMER_KIT_INSTALLER_PATH -ArgumentList @('/SP-','/SILENT','/CLOSEAPPLICATIONS','/MERGETASKS=!installstreamcable') -Verb RunAs",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
        })
        .await
        .map_err(|e| format!("Failed to join installer launcher task: {e}"))?
        .map_err(|e| format!("Failed to launch installer: {e}"))?;

        if !launch_res.success() {
            return Err(
                "Update cancelled or Administrator permission was declined in the Windows UAC prompt."
                    .into(),
            );
        }

        Ok(format!(
            "Installer for {tag_name} launched — Streamer Kit will update and relaunch automatically."
        ))
    }

    #[cfg(not(windows))]
    {
        Ok(format!(
            "Downloaded installer to {} (Windows required to execute).",
            final_path.display()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_trusted_urls_and_rejects_spoofing() {
        assert!(is_trusted_release_download_url(
            "https://github.com/HrithikkShinde/streamer-kit-plus/releases/download/v0.1.0-build.7/StreamerKit-Setup-0.1.0.exe"
        ));
        assert!(!is_trusted_release_download_url(
            "http://github.com/HrithikkShinde/streamer-kit-plus/releases/download/v0.1.0-build.7/StreamerKit-Setup-0.1.0.exe"
        ));
        assert!(!is_trusted_release_download_url(
            "https://evil.example/HrithikkShinde/streamer-kit-plus/releases/download/v1/StreamerKit-Setup-0.1.0.exe"
        ));
        assert!(!is_trusted_release_download_url(
            "https://github.com/HrithikkShinde/streamer-kit-plus/releases/download/v1/../../evil.exe"
        ));
        assert!(!is_trusted_release_download_url(
            "https://github.com/HrithikkShinde/streamer-kit-plus/releases/download/v1/not-streamer-kit.exe"
        ));
    }

    #[test]
    fn validates_installer_filenames() {
        assert!(is_valid_installer_filename("StreamerKit-Setup-0.1.0.exe"));
        assert!(!is_valid_installer_filename("../StreamerKit-Setup-0.1.0.exe"));
        assert!(!is_valid_installer_filename("StreamerKit-Setup-0.1.0.bat"));
        assert!(!is_valid_installer_filename("StreamerKit.exe"));
    }

    #[test]
    fn parses_and_compares_build_numbers_for_update_and_rollback() {
        assert_eq!(parse_build_number("v0.1.0-build.12"), Some(12));
        assert_eq!(parse_build_number("v0.2.0-build-3"), Some(3));
        assert_eq!(parse_build_number("latest-build"), None);

        let cur = AppVersionInfo {
            current_version: "0.1.0".into(),
            current_build_tag: "v0.1.0-build.5".into(),
            current_build_number: Some(5),
            repo_slug: REPO_SLUG.into(),
        };
        assert_eq!(
            compare_release_to_current("v0.1.0-build.6", Some(6), &cur),
            std::cmp::Ordering::Greater
        );
        assert_eq!(
            compare_release_to_current("v0.1.0-build.5", Some(5), &cur),
            std::cmp::Ordering::Equal
        );
        assert_eq!(
            compare_release_to_current("v0.1.0-build.4", Some(4), &cur),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            compare_release_to_current("v0.2.0", None, &cur),
            std::cmp::Ordering::Greater
        );
        assert!(parse_semver_tuple("v0.2.0") > parse_semver_tuple("v0.1.0-build.99"));
    }

    #[test]
    fn normalizes_release_display_names_including_truncated_legacy_titles() {
        assert_eq!(
            format_release_display_name(
                Some("Streamer Kit v0.1.0 (Build"),
                "v0.1.0-build.8",
                Some(8)
            ),
            "v0.1.0 (Build 8)"
        );
        assert_eq!(
            format_release_display_name(
                Some("Streamer Kit v0.2.0"),
                "v0.2.0",
                None
            ),
            "v0.2.0"
        );
        assert_eq!(
            format_release_display_name(Some("Streamer Kit (Build"), "custom-tag", None),
            "custom-tag"
        );
    }

    #[test]
    fn computes_standard_sha256_vectors_and_parses_github_digests() {
        let empty = Sha256Hasher::new().finalize_hex();
        assert_eq!(
            empty,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );

        let mut h_abc = Sha256Hasher::new();
        h_abc.update(b"ab");
        h_abc.update(b"c");
        assert_eq!(
            h_abc.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let mut h_multi = Sha256Hasher::new();
        let long_msg = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        h_multi.update(&long_msg[..17]);
        h_multi.update(&long_msg[17..]);
        assert_eq!(
            h_multi.finalize_hex(),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );

        assert_eq!(
            parse_sha256_digest(Some(
                "sha256:69AE6F2179D731C78F0094FEA0123456789ABCDEF0123456789ABCDEF0123456"
            )),
            Some("69ae6f2179d731c78f0094fea0123456789abcdef0123456789abcdef0123456".to_string())
        );
        assert_eq!(parse_sha256_digest(Some("sha256:short")), None);
        assert_eq!(parse_sha256_digest(None), None);
    }
}
