//! 检查更新：在 GitHub 的发布列表里找这一端有没有比自己新的版本。
//!
//! 桌面端（Mac、Windows）发 `v*` 标签，Android 发 `android-v*`，iOS 发 `ios-v*`，三套版本号互不相干。
//! main 上每次提交还会更新滚动的 `nightly` 预发布，它的说明里每端一行，记着这一端最新构建的提交
//! （见 tools/publish-nightly.sh）。正式版只和同一端更高的正式版比；nightly 版只看这一端的
//! nightly 有没有换成别的提交。
//!
//! 这里只做判断、不联网：桌面端和手机端各自用自己的网络库取 [`RELEASES_URL`]，再交给 [`check`]。

use serde::{Deserialize, Serialize};

/// GitHub 的发布列表（新的在前；正式版、手机版和 nightly 都在里面）。
pub const RELEASES_URL: &str = "https://api.github.com/repos/jizizr/uulan/releases?per_page=40";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Desktop,
    Android,
    Ios,
}

impl Channel {
    pub fn from_name(s: &str) -> Option<Channel> {
        match s {
            "desktop" => Some(Channel::Desktop),
            "android" => Some(Channel::Android),
            "ios" => Some(Channel::Ios),
            _ => None,
        }
    }

    fn tag_prefix(self) -> &'static str {
        match self {
            Channel::Desktop => "v",
            Channel::Android => "android-v",
            Channel::Ios => "ios-v",
        }
    }

    fn nightly_marker(self) -> &'static str {
        match self {
            Channel::Desktop => "<!-- nightly:desktop -->",
            Channel::Android => "<!-- nightly:android -->",
            Channel::Ios => "<!-- nightly:ios -->",
        }
    }
}

/// 比这一端新的版本。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Update {
    /// "0.5.0"；nightly 是它的提交号 "abc1234"。
    pub version: String,
    pub nightly: bool,
    /// 发布页，「前往下载」打开它。
    pub url: String,
    /// 发布日期 "2026-12-08"（UTC），可能为空。
    pub date: String,
    /// 更新说明的前几条（正式版才有）。
    pub notes: Vec<String>,
}

impl Update {
    /// 给人看的版本："0.5.0"，nightly 是「测试版 abc1234」。
    pub fn label(&self) -> String {
        if self.nightly {
            format!("测试版 {}", self.version)
        } else {
            self.version.clone()
        }
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
}

type Semver = (u32, u32, u32);

/// "0.4.0" -> (0, 4, 0)：正好三段数字，别的（"0.5.0-beta"）不算。
fn semver(s: &str) -> Option<Semver> {
    let mut it = s.trim().split('.').map(|p| p.parse::<u32>().ok());
    let v = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(v)
}

/// 这一份的版本，照各端「关于」里的写法："0.4.0"，或 CI 的 nightly 构建 "0.4.0-nightly (abc1234)"。
fn parse_current(s: &str) -> Option<(Semver, Option<String>)> {
    let s = s.trim();
    match s.split_once("-nightly") {
        Some((base, rest)) => {
            let sha: String = rest.chars().filter(|c| c.is_ascii_hexdigit()).collect();
            Some((semver(base)?, (!sha.is_empty()).then_some(sha.to_ascii_lowercase())))
        }
        None => Some((semver(s)?, None)),
    }
}

/// nightly 说明里这一端那行的提交号：| 桌面端 | [`7902c18`](…/commit/…) | … <!-- nightly:desktop --> |
fn nightly_sha(body: &str, channel: Channel) -> Option<String> {
    let line = body.lines().find(|l| l.contains(channel.nightly_marker()))?;
    let start = line.find("[`")? + 2;
    let len = line[start..].find('`')?;
    let sha = &line[start..start + len];
    (sha.len() >= 7 && sha.chars().all(|c| c.is_ascii_hexdigit())).then(|| sha.to_ascii_lowercase())
}

/// 更新说明里的前三条要点（"- xxx"），跳过「下载」一节里列文件名的行。
fn highlights(body: &str) -> Vec<String> {
    body.lines()
        .filter_map(|l| l.trim().strip_prefix("- "))
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('`'))
        .take(3)
        .map(String::from)
        .collect()
}

fn date(r: &Release) -> String {
    r.published_at.as_deref().map(|d| d.chars().take(10).collect()).unwrap_or_default()
}

/// `releases_json` 是 [`RELEASES_URL`] 的内容，`current` 是这一份的版本（见 parse_current）。
/// Ok(None)：已经是最新。Err：内容不是发布列表（GitHub 限流的提示、要登录的 Wi-Fi 网页……）。
pub fn check(releases_json: &str, channel: Channel, current: &str) -> Result<Option<Update>, String> {
    let releases: Vec<Release> = serde_json::from_str(releases_json).map_err(|_| {
        let head: String = releases_json.trim().chars().take(120).collect();
        format!("GitHub 的回复不是发布列表：{head}")
    })?;
    let (mine, sha) = parse_current(current).ok_or_else(|| format!("看不懂这一份的版本号「{current}」"))?;
    if let Some(sha) = sha {
        // nightly 版：这一端的 nightly 换了提交，就是有新的测试版。
        let Some(r) = releases.iter().find(|r| r.tag_name == "nightly" && !r.draft) else { return Ok(None) };
        let Some(latest) = r.body.as_deref().and_then(|b| nightly_sha(b, channel)) else { return Ok(None) };
        if latest.starts_with(&sha) || sha.starts_with(&latest) {
            return Ok(None);
        }
        return Ok(Some(Update {
            version: latest[..7].to_string(),
            nightly: true,
            url: r.html_url.clone(),
            date: date(r),
            notes: Vec::new(),
        }));
    }
    let best = releases
        .iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| Some((semver(r.tag_name.strip_prefix(channel.tag_prefix())?)?, r)))
        .max_by_key(|(v, _)| *v);
    Ok(best.filter(|(v, _)| *v > mine).map(|((a, b, c), r)| Update {
        version: format!("{a}.{b}.{c}"),
        nightly: false,
        url: r.html_url.clone(),
        date: date(r),
        notes: r.body.as_deref().map(highlights).unwrap_or_default(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, prerelease: bool, body: &str) -> serde_json::Value {
        serde_json::json!({
            "tag_name": tag,
            "html_url": format!("https://github.com/jizizr/uulan/releases/tag/{tag}"),
            "draft": false,
            "prerelease": prerelease,
            "body": body,
            "published_at": "2026-12-07T13:53:21Z",
        })
    }

    fn nightly_body(desktop: &str, android: &str) -> String {
        format!(
            "滚动测试版\n\n| 平台 | 最新构建提交 | 更新时间 (UTC) | 文件 |\n|---|---|---|---|\n\
             | 桌面端 | [`{desktop}`](https://github.com/jizizr/uulan/commit/{desktop}aaaa) | 2026-12-08 08:37 | x <!-- nightly:desktop --> |\n\
             | Android | {android} | — | y <!-- nightly:android --> |\n\
             | iOS | 尚未构建 | — | z <!-- nightly:ios --> |\n"
        )
    }

    fn list() -> String {
        serde_json::json!([
            release("nightly", true, &nightly_body("7902c18", "[`1234567`](https://x/commit/1234567)")),
            release("v0.5.0-beta", true, ""),
            release("v0.4.0", false, "## 功能\n\n- 系统服务\n- 传文件\n\n## 下载\n\n- `uulan.pkg`：Mac\n- 隐私屏\n- 第四条"),
            release("ios-v0.1.0", false, ""),
            release("android-v0.2.0", false, "## 功能\n\n- 触控板拖拽"),
            release("android-v0.1.0", false, ""),
            release("v0.3.0", false, ""),
        ])
        .to_string()
    }

    #[test]
    fn stable_builds_see_the_newest_release_of_their_own_platform() {
        let u = check(&list(), Channel::Desktop, "0.3.0").unwrap().unwrap();
        assert_eq!(u.version, "0.4.0");
        assert!(!u.nightly);
        assert_eq!(u.url, "https://github.com/jizizr/uulan/releases/tag/v0.4.0");
        assert_eq!(u.date, "2026-12-07");
        // The download lines are skipped; three points at most.
        assert_eq!(u.notes, ["系统服务", "传文件", "隐私屏"]);
        assert_eq!(check(&list(), Channel::Desktop, "0.4.0").unwrap(), None);
        // A pre-release (v0.5.0-beta) is not offered, nor is a newer version of another platform.
        assert_eq!(check(&list(), Channel::Desktop, "0.4.1").unwrap(), None);
        let a = check(&list(), Channel::Android, "0.1.0").unwrap().unwrap();
        assert_eq!((a.version.as_str(), a.notes.as_slice()), ("0.2.0", ["触控板拖拽".to_string()].as_slice()));
        assert_eq!(check(&list(), Channel::Ios, "0.1.0").unwrap(), None);
        // Versions compare as numbers, not text.
        let many = serde_json::json!([release("v0.10.0", false, ""), release("v0.9.0", false, "")]).to_string();
        assert_eq!(check(&many, Channel::Desktop, "0.9.0").unwrap().unwrap().version, "0.10.0");
    }

    #[test]
    fn nightly_builds_follow_their_platforms_nightly_commit() {
        assert_eq!(check(&list(), Channel::Desktop, "0.4.0-nightly (7902c18)").unwrap(), None);
        let u = check(&list(), Channel::Desktop, "0.4.0-nightly (c103bfa)").unwrap().unwrap();
        assert_eq!((u.version.as_str(), u.nightly, u.label()), ("7902c18", true, "测试版 7902c18".to_string()));
        assert_eq!(u.url, "https://github.com/jizizr/uulan/releases/tag/nightly");
        // Each platform reads its own row; a platform not built yet has nothing to offer.
        assert_eq!(check(&list(), Channel::Android, "0.1.0-nightly (c103bfa)").unwrap().unwrap().version, "1234567");
        assert_eq!(check(&list(), Channel::Ios, "0.1.0-nightly (c103bfa)").unwrap(), None);
        // A nightly build is not offered stable releases.
        assert_eq!(check(&list(), Channel::Desktop, "0.3.0-nightly (7902c18)").unwrap(), None);
    }

    #[test]
    fn bad_replies_and_versions_are_errors() {
        let limited = r#"{"message":"API rate limit exceeded for 1.2.3.4.","documentation_url":"x"}"#;
        assert!(check(limited, Channel::Desktop, "0.4.0").unwrap_err().contains("rate limit"));
        assert!(check("<html>登录</html>", Channel::Desktop, "0.4.0").is_err());
        assert!(check("[]", Channel::Desktop, "dev").is_err());
        assert_eq!(check("[]", Channel::Desktop, "0.4.0").unwrap(), None);
        assert_eq!(parse_current("0.4.0 (12)"), None);
        assert_eq!(semver("1.2"), None);
        assert_eq!(semver("1.2.3.4"), None);
    }
}
