//! 更新检查的纯逻辑：解析 GitHub Release、比较版本号、按平台选择安装资产。
//!
//! 网络请求由各平台壳负责，这里不引入 HTTP 依赖，便于单独测试。

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    pub html_url: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_name: String,
    pub release_notes: String,
    pub release_url: String,
    pub published_at: String,
    pub platform: String,
    pub asset_name: Option<String>,
    pub download_url: Option<String>,
    pub asset_size: Option<u64>,
    pub asset_sha256: Option<String>,
}

pub fn parse_github_release(json: &str) -> Result<ReleaseInfo, String> {
    let release: ReleaseInfo = serde_json::from_str(json).map_err(|error| error.to_string())?;
    let tag = release.tag_name.trim();
    if tag.is_empty() {
        return Err("release tag_name is empty".to_string());
    }
    if release.html_url.trim().is_empty() {
        return Err("release html_url is empty".to_string());
    }
    Ok(release)
}

/// 比较两个语义化版本号（允许 `v` 前缀和预发布后缀），返回 `latest` 是否比 `current` 新。
pub fn is_newer_version(latest: &str, current: &str) -> Result<bool, String> {
    let latest = parse_version(latest)?;
    let current = parse_version(current)?;
    Ok(match latest.core.cmp(&current.core) {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => match (&latest.pre, &current.pre) {
            (None, None) => false,
            (None, Some(_)) => true,
            (Some(_), None) => false,
            (Some(a), Some(b)) => compare_prerelease(a, b) == Ordering::Greater,
        },
    })
}

/// 按平台选择发布资产。平台取值：`macos`、`android`、`windows-x64`、`windows-arm64`。
pub fn select_asset<'a>(assets: &'a [ReleaseAsset], platform: &str) -> Option<&'a ReleaseAsset> {
    let platform = platform.trim().to_ascii_lowercase();
    assets
        .iter()
        .filter_map(|asset| asset_score(asset, &platform).map(|score| (score, asset)))
        .max_by_key(|(score, _)| *score)
        .map(|(_, asset)| asset)
}

pub fn check_github_release(
    release_json: &str,
    current_version: &str,
    platform: &str,
) -> Result<UpdateInfo, String> {
    let release = parse_github_release(release_json)?;
    let latest_version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let has_update = is_newer_version(&latest_version, current_version)?;
    let asset = select_asset(&release.assets, platform);
    Ok(UpdateInfo {
        current_version: current_version.to_string(),
        latest_version,
        has_update,
        release_name: release
            .name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| release.tag_name.clone()),
        release_notes: release.body.unwrap_or_default(),
        release_url: release.html_url,
        published_at: release.published_at.unwrap_or_default(),
        platform: platform.to_string(),
        asset_name: asset.map(|item| item.name.clone()),
        download_url: asset.map(|item| item.browser_download_url.clone()),
        asset_size: asset.and_then(|item| (item.size > 0).then_some(item.size)),
        asset_sha256: asset.and_then(asset_sha256),
    })
}

fn asset_sha256(asset: &ReleaseAsset) -> Option<String> {
    let digest = asset.digest.as_deref()?.trim();
    let prefix = digest.get(..7)?;
    if !prefix.eq_ignore_ascii_case("sha256:") {
        return None;
    }
    let value = digest[7..].trim().to_ascii_lowercase();
    (!value.is_empty()).then_some(value)
}

struct ParsedVersion {
    core: Vec<u64>,
    pre: Option<Vec<String>>,
}

fn parse_version(raw: &str) -> Result<ParsedVersion, String> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() {
        return Err("version is empty".to_string());
    }
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    let (core_part, pre_part) = match without_build.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (without_build, None),
    };
    let mut core = Vec::new();
    for part in core_part.split('.') {
        let number: u64 = part
            .parse()
            .map_err(|_| format!("invalid version: {raw}"))?;
        core.push(number);
    }
    if core.is_empty() {
        return Err(format!("invalid version: {raw}"));
    }
    let pre = pre_part
        .filter(|value| !value.is_empty())
        .map(|value| value.split('.').map(str::to_string).collect());
    Ok(ParsedVersion { core, pre })
}

fn compare_prerelease(left: &[String], right: &[String]) -> Ordering {
    for (a, b) in left.iter().zip(right.iter()) {
        let ordering = match (a.parse::<u64>(), b.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => a.cmp(b),
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    left.len().cmp(&right.len())
}

fn asset_score(asset: &ReleaseAsset, platform: &str) -> Option<u32> {
    let name = asset.name.to_ascii_lowercase();
    let url = asset.browser_download_url.to_ascii_lowercase();
    if name.is_empty() || url.is_empty() {
        return None;
    }
    if platform == "android" {
        return name.ends_with(".apk").then_some(100);
    }
    if platform == "macos" {
        let mut score = if name.ends_with(".dmg") {
            100
        } else if name.ends_with(".pkg") {
            80
        } else if name.ends_with(".zip") && name.contains("mac") {
            60
        } else {
            return None;
        };
        if name.contains("universal") || name.contains("universal2") {
            score += 20;
        }
        if name.contains("macos") || name.contains("mac") || name.contains("darwin") {
            score += 10;
        }
        return Some(score);
    }
    if platform.starts_with("windows") {
        let arm = platform.contains("arm64") || platform.contains("aarch64");
        let mut score =
            if name.ends_with(".exe") && (name.contains("setup") || name.contains("installer")) {
                100
            } else if name.ends_with(".msi") {
                80
            } else {
                return None;
            };
        let has_arm = name.contains("arm64") || name.contains("aarch64");
        let has_x64 = name.contains("x64") || name.contains("x86_64") || name.contains("amd64");
        if arm {
            if has_x64 && !has_arm {
                return None;
            }
            if has_arm {
                score += 20;
            }
        } else {
            if has_arm && !has_x64 {
                return None;
            }
            if has_x64 {
                score += 20;
            }
        }
        return Some(score);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAYLOAD: &str = r#"{
        "tag_name": "v0.2.0",
        "name": "LiteMD 0.2.0",
        "html_url": "https://github.com/Gouxinlijian/LiteMD/releases/tag/v0.2.0",
        "body": "fixes",
        "published_at": "2026-12-28T00:00:00Z",
        "assets": [
            {"name": "LiteMD-0.2.0-win-x64-setup.exe", "browser_download_url": "https://example.com/win", "size": 1},
            {"name": "LiteMD-0.2.0-arm64.apk", "browser_download_url": "https://example.com/apk", "size": 2},
            {"name": "LiteMD-0.2.0-macos.dmg", "browser_download_url": "https://example.com/dmg", "size": 3, "digest": "sha256:ABC123"}
        ]
    }"#;

    #[test]
    fn compares_versions_with_prefix_and_prerelease() {
        assert_eq!(is_newer_version("0.2.0", "0.1.0"), Ok(true));
        assert_eq!(is_newer_version("v0.1.0", "0.1.0"), Ok(false));
        assert_eq!(is_newer_version("0.1.0", "0.1.0"), Ok(false));
        assert_eq!(is_newer_version("0.1.0", "0.1.0-beta.1"), Ok(true));
        assert_eq!(is_newer_version("0.1.0-beta.2", "0.1.0-beta.1"), Ok(true));
        assert_eq!(is_newer_version("0.1.0-beta.1", "0.1.0"), Ok(false));
        assert!(is_newer_version("abc", "0.1.0").is_err());
    }

    #[test]
    fn selects_platform_assets() {
        let release = parse_github_release(PAYLOAD).unwrap();
        assert_eq!(
            select_asset(&release.assets, "windows-x64").map(|a| a.name.as_str()),
            Some("LiteMD-0.2.0-win-x64-setup.exe")
        );
        assert_eq!(
            select_asset(&release.assets, "android").map(|a| a.name.as_str()),
            Some("LiteMD-0.2.0-arm64.apk")
        );
        assert_eq!(
            select_asset(&release.assets, "macos").map(|a| a.name.as_str()),
            Some("LiteMD-0.2.0-macos.dmg")
        );
        assert!(select_asset(&release.assets, "windows-arm64").is_none());
    }

    #[test]
    fn builds_update_info() {
        let info = check_github_release(PAYLOAD, "0.1.0", "macos").unwrap();
        assert!(info.has_update);
        assert_eq!(info.latest_version, "0.2.0");
        assert_eq!(info.release_name, "LiteMD 0.2.0");
        assert_eq!(
            info.download_url.as_deref(),
            Some("https://example.com/dmg")
        );
        assert_eq!(info.asset_size, Some(3));
        assert_eq!(info.asset_sha256.as_deref(), Some("abc123"));

        let same = check_github_release(PAYLOAD, "0.2.0", "android").unwrap();
        assert!(!same.has_update);
    }
}
