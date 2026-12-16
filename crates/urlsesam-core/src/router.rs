use std::env;
use std::path::Path;

use regex::Regex;
use url::Url;

use crate::config::{Config, Rule, Target};
use crate::discover::{
    DiscoveredTargets, describe_target, find_browser, find_chromium_profile, find_firefox_profile,
};
use crate::url_clean::clean_url;

pub const URLSESAM_DEPTH_ENV: &str = "URLSESAM_DEPTH";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchPlan {
    DirectCommand { program: String, args: Vec<String> },
    OpenPicker { url: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteDecision {
    pub original_url: String,
    pub final_url: String,
    pub host: String,
    pub matched_rule_id: Option<String>,
    pub matched_rule_name: Option<String>,
    pub target: Target,
    pub target_label: String,
    pub plan: LaunchPlan,
    pub warning: Option<String>,
}

pub fn current_depth() -> u32 {
    env::var(URLSESAM_DEPTH_ENV)
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0)
}

pub fn normalize_input_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if Url::parse(trimmed).is_ok() {
        return trimmed.to_string();
    }
    let path = Path::new(trimmed);
    if path.is_absolute() || path.exists() {
        if let Ok(abs) = std::fs::canonicalize(path)
            && let Ok(u) = Url::from_file_path(abs)
        {
            return u.into();
        }
        return format!("file://{trimmed}");
    }
    trimmed.to_string()
}

pub fn validate_regex(pattern: &str) -> Result<(), String> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    Regex::new(trimmed).map(|_| ()).map_err(|e| e.to_string())
}

pub fn extract_host(url_str: &str) -> String {
    Url::parse(url_str)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
        })
        .unwrap_or_default()
}

pub fn route_url(raw_url: &str, config: &Config, discovered: &DiscoveredTargets) -> RouteDecision {
    let normalized = normalize_input_url(raw_url);
    let final_url = clean_url(&normalized, &config.url_processing);
    let parsed = Url::parse(&final_url).ok();
    let host = parsed
        .as_ref()
        .and_then(|u| u.host_str())
        .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
        .unwrap_or_default();
    let path = parsed.as_ref().map(|u| u.path()).unwrap_or("");
    let raw_query = parsed.as_ref().and_then(|u| u.query()).unwrap_or("");
    let decoded_query = parsed
        .as_ref()
        .map(|u| {
            u.query_pairs()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("&")
        })
        .unwrap_or_default();

    let mut matched_rule: Option<&Rule> = None;
    for rule in &config.rules {
        if !rule.enabled {
            continue;
        }
        if rule_matches(rule, &final_url, &host, path, raw_query, &decoded_query) {
            matched_rule = Some(rule);
            break;
        }
    }

    let target = matched_rule
        .map(|r| r.target.clone())
        .unwrap_or_else(|| config.default_target.clone());

    build_decision(
        raw_url.to_string(),
        final_url,
        host,
        matched_rule.map(|r| r.id.clone()),
        matched_rule.map(|r| r.name.clone()),
        target,
        config,
        discovered,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_decision(
    original_url: String,
    final_url: String,
    host: String,
    matched_rule_id: Option<String>,
    matched_rule_name: Option<String>,
    target: Target,
    config: &Config,
    discovered: &DiscoveredTargets,
) -> RouteDecision {
    let desc = describe_target(&target, config, discovered);
    let (plan, warning) = resolve_launch_plan(&target, &final_url, config, discovered);
    RouteDecision {
        original_url,
        final_url,
        host,
        matched_rule_id,
        matched_rule_name,
        target,
        target_label: desc.label,
        plan,
        warning,
    }
}

pub fn fallback_non_self_plan(url: &str, discovered: &DiscoveredTargets) -> Option<LaunchPlan> {
    if let Some(ff) = discovered
        .firefox_profiles
        .iter()
        .find(|p| p.is_default)
        .or_else(|| discovered.firefox_profiles.first())
    {
        let mut args = ff.base_args.clone();
        args.push("--profile".to_string());
        args.push(ff.abs_path.to_string_lossy().into_owned());
        args.push(url.to_string());
        return Some(LaunchPlan::DirectCommand {
            program: ff.binary.clone(),
            args,
        });
    }
    if let Some(ch) = discovered.chromium_profiles.first() {
        let mut args = ch.base_args.clone();
        args.push(format!("--profile-directory={}", ch.profile_dir));
        args.push(url.to_string());
        return Some(LaunchPlan::DirectCommand {
            program: ch.binary.clone(),
            args,
        });
    }
    if let Some(br) = discovered.browsers.first()
        && let Some((program, args)) = expand_desktop_exec(&br.exec, url)
    {
        return Some(LaunchPlan::DirectCommand { program, args });
    }
    None
}

fn resolve_launch_plan(
    target: &Target,
    url: &str,
    config: &Config,
    discovered: &DiscoveredTargets,
) -> (LaunchPlan, Option<String>) {
    match target {
        Target::Picker => (
            LaunchPlan::OpenPicker {
                url: url.to_string(),
            },
            None,
        ),
        Target::FirefoxProfile {
            profile,
            installation,
            new_window,
        } => {
            if let Some(ff) = find_firefox_profile(discovered, profile, installation.as_deref()) {
                let mut args = ff.base_args.clone();
                args.push("--profile".to_string());
                args.push(ff.abs_path.to_string_lossy().into_owned());
                if *new_window {
                    args.push("--new-window".to_string());
                }
                args.push(url.to_string());
                (
                    LaunchPlan::DirectCommand {
                        program: ff.binary.clone(),
                        args,
                    },
                    None,
                )
            } else {
                let mut fallback_args = vec![];
                if *new_window {
                    fallback_args.push("--new-window".to_string());
                }
                fallback_args.push(url.to_string());
                (
                    LaunchPlan::DirectCommand {
                        program: "firefox".to_string(),
                        args: fallback_args,
                    },
                    Some(format!(
                        "Firefox profile '{profile}' not found; falling back to default firefox"
                    )),
                )
            }
        }
        Target::ChromiumProfile {
            browser_id,
            profile_dir,
            new_window,
        } => {
            if let Some(ch) = find_chromium_profile(discovered, browser_id, profile_dir) {
                let mut args = ch.base_args.clone();
                args.push(format!("--profile-directory={}", ch.profile_dir));
                if *new_window {
                    args.push("--new-window".to_string());
                }
                args.push(url.to_string());
                (
                    LaunchPlan::DirectCommand {
                        program: ch.binary.clone(),
                        args,
                    },
                    None,
                )
            } else if let Some(plan) = fallback_non_self_plan(url, discovered) {
                (
                    plan,
                    Some(format!(
                        "Chromium profile '{browser_id}/{profile_dir}' not found; using fallback"
                    )),
                )
            } else {
                (
                    LaunchPlan::DirectCommand {
                        program: browser_id.clone(),
                        args: vec![
                            format!("--profile-directory={profile_dir}"),
                            url.to_string(),
                        ],
                    },
                    Some(format!(
                        "Chromium profile '{browser_id}/{profile_dir}' not discovered"
                    )),
                )
            }
        }
        Target::Browser { desktop_id } => {
            if let Some(br) = find_browser(discovered, desktop_id)
                && let Some((program, args)) = expand_desktop_exec(&br.exec, url)
            {
                return (LaunchPlan::DirectCommand { program, args }, None);
            }
            if let Some(plan) = fallback_non_self_plan(url, discovered) {
                (
                    plan,
                    Some(format!(
                        "Desktop browser '{desktop_id}' unavailable; using fallback"
                    )),
                )
            } else {
                (
                    LaunchPlan::DirectCommand {
                        program: "firefox".to_string(),
                        args: vec![url.to_string()],
                    },
                    Some(format!("Desktop browser '{desktop_id}' not found")),
                )
            }
        }
        Target::CustomCommand { id } => {
            if let Some(ct) = config.custom_targets.iter().find(|c| c.id == *id) {
                let mut replaced = false;
                let mut args: Vec<String> = ct
                    .args
                    .iter()
                    .map(|a| {
                        if a.contains("{url}") {
                            replaced = true;
                            a.replace("{url}", url)
                        } else {
                            a.clone()
                        }
                    })
                    .collect();
                if !replaced {
                    args.push(url.to_string());
                }
                (
                    LaunchPlan::DirectCommand {
                        program: ct.program.clone(),
                        args,
                    },
                    None,
                )
            } else if let Some(plan) = fallback_non_self_plan(url, discovered) {
                (
                    plan,
                    Some(format!("Custom command '{id}' not found; using fallback")),
                )
            } else {
                (
                    LaunchPlan::OpenPicker {
                        url: url.to_string(),
                    },
                    Some(format!("Custom command '{id}' not found")),
                )
            }
        }
    }
}

fn rule_matches(
    rule: &Rule,
    full_url: &str,
    host: &str,
    path: &str,
    raw_query: &str,
    decoded_query: &str,
) -> bool {
    let has_any_criteria = !rule.hosts.is_empty()
        || !rule.path_prefixes.is_empty()
        || !rule.query_contains.is_empty()
        || !rule.url_regex.trim().is_empty();

    if !has_any_criteria {
        return false;
    }

    if !rule.hosts.is_empty() && !rule.hosts.iter().any(|pat| host_matches(pat, host)) {
        return false;
    }

    if !rule.path_prefixes.is_empty()
        && !rule.path_prefixes.iter().any(|pat| path_matches(pat, path))
    {
        return false;
    }

    if !rule.query_contains.is_empty() {
        let raw_lower = raw_query.to_ascii_lowercase();
        let dec_lower = decoded_query.to_ascii_lowercase();
        let matched = rule.query_contains.iter().any(|needle| {
            let n = needle.trim().to_ascii_lowercase();
            !n.is_empty() && (raw_lower.contains(&n) || dec_lower.contains(&n))
        });
        if !matched {
            return false;
        }
    }

    if !rule.url_regex.trim().is_empty() {
        let Ok(re) = Regex::new(rule.url_regex.trim()) else {
            return false;
        };
        if !re.is_match(full_url) {
            return false;
        }
    }

    true
}

pub fn host_matches(pattern: &str, host: &str) -> bool {
    let pat = pattern.trim().trim_end_matches('.').to_ascii_lowercase();
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if pat.is_empty() || h.is_empty() {
        return false;
    }
    if let Some(domain) = pat.strip_prefix('.') {
        return h == domain || h.ends_with(&pat);
    }
    if pat.contains('*') || pat.contains('?') {
        return glob_match(&pat, &h);
    }
    h == pat
}

pub fn path_matches(pattern: &str, path: &str) -> bool {
    let pat = pattern.trim();
    if pat.is_empty() {
        return false;
    }
    if pat.contains('*') || pat.contains('?') {
        return glob_match(pat, path);
    }
    path.starts_with(pat)
}

pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

pub fn expand_desktop_exec(exec_line: &str, url: &str) -> Option<(String, Vec<String>)> {
    let tokens = split_desktop_exec(exec_line);
    if tokens.is_empty() {
        return None;
    }
    let program = tokens[0].clone();
    let mut args = Vec::new();
    let mut inserted_url = false;

    for tok in tokens.into_iter().skip(1) {
        match tok.as_str() {
            "%u" | "%U" | "%f" | "%F" => {
                args.push(url.to_string());
                inserted_url = true;
            }
            "%i" | "%c" | "%k" => {}
            _ if tok.contains("%u") || tok.contains("%U") => {
                args.push(tok.replace("%u", url).replace("%U", url));
                inserted_url = true;
            }
            _ => args.push(tok),
        }
    }

    if !inserted_url {
        args.push(url.to_string());
    }
    Some((program, args))
}

fn split_desktop_exec(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = input.chars().peekable();
    let mut in_token = false;

    while let Some(ch) = chars.next() {
        if let Some(q) = quote {
            if ch == '\\' && q == '"' {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            } else if ch == q {
                quote = None;
            } else {
                cur.push(ch);
            }
        } else {
            match ch {
                '"' | '\'' => {
                    quote = Some(ch);
                    in_token = true;
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                        in_token = true;
                    }
                }
                c if c.is_whitespace() => {
                    if in_token {
                        out.push(std::mem::take(&mut cur));
                        in_token = false;
                    }
                }
                c => {
                    cur.push(c);
                    in_token = true;
                }
            }
        }
    }
    if in_token {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::config::{CustomTarget, UrlProcessing};
    use crate::discover::{DesktopBrowserInfo, FirefoxProfileInfo};

    fn sample_discovered() -> DiscoveredTargets {
        DiscoveredTargets {
            firefox_profiles: vec![
                FirefoxProfileInfo {
                    installation_id: "firefox".to_string(),
                    installation_label: "Firefox".to_string(),
                    binary: "firefox".to_string(),
                    base_args: Vec::new(),
                    name: "personal".to_string(),
                    dir_name: "aaa11111.default-release".to_string(),
                    abs_path: PathBuf::from(
                        "/home/u/.config/mozilla/firefox/aaa11111.default-release",
                    ),
                    avatar: None,
                    theme_fg: None,
                    theme_bg: None,
                    is_default: true,
                },
                FirefoxProfileInfo {
                    installation_id: "firefox".to_string(),
                    installation_label: "Firefox".to_string(),
                    binary: "firefox".to_string(),
                    base_args: Vec::new(),
                    name: "work".to_string(),
                    dir_name: "bbb22222.Profile 1".to_string(),
                    abs_path: PathBuf::from("/home/u/.config/mozilla/firefox/bbb22222.Profile 1"),
                    avatar: None,
                    theme_fg: None,
                    theme_bg: None,
                    is_default: false,
                },
            ],
            chromium_profiles: vec![],
            browsers: vec![DesktopBrowserInfo {
                desktop_id: "org.chromium.Chromium.desktop".to_string(),
                name: "Chromium".to_string(),
                exec: "\"/usr/bin/chromium\" --new-window %U".to_string(),
                icon: None,
                source_path: PathBuf::from("/usr/share/applications/org.chromium.Chromium.desktop"),
            }],
        }
    }

    #[test]
    fn host_matching_supports_exact_apex_and_glob() {
        assert!(host_matches("github.com", "GitHub.com."));
        assert!(!host_matches("github.com", "gist.github.com"));
        assert!(host_matches(".acme.com", "acme.com"));
        assert!(host_matches(".acme.com", "app.acme.com"));
        assert!(!host_matches(".acme.com", "notacme.com"));
        assert!(host_matches("*.acme.com", "api.acme.com"));
        assert!(!host_matches("*.acme.com", "acme.com"));
        assert!(host_matches("*staging*", "admin.staging.example"));
    }

    #[test]
    fn rule_ordering_disabled_and_default_fallback() {
        let disc = sample_discovered();
        let cfg = Config {
            version: 1,
            url_processing: UrlProcessing::default(),
            default_target: Target::FirefoxProfile {
                profile: "personal".to_string(),
                installation: Some("firefox".to_string()),
                new_window: false,
            },
            custom_targets: vec![CustomTarget {
                id: "mpv".to_string(),
                label: "MPV".to_string(),
                program: "mpv".to_string(),
                args: vec!["{url}".to_string()],
            }],
            rules: vec![
                Rule {
                    id: "disabled".to_string(),
                    name: "Disabled".to_string(),
                    enabled: false,
                    hosts: vec!["github.com".to_string()],
                    target: Target::Picker,
                    ..Default::default()
                },
                Rule {
                    id: "acme-gh".to_string(),
                    name: "Acme GitHub".to_string(),
                    enabled: true,
                    hosts: vec!["github.com".to_string()],
                    path_prefixes: vec!["/acme-".to_string()],
                    target: Target::FirefoxProfile {
                        profile: "work".to_string(),
                        installation: None,
                        new_window: false,
                    },
                    ..Default::default()
                },
                Rule {
                    id: "yt".to_string(),
                    name: "YouTube".to_string(),
                    enabled: true,
                    hosts: vec![".youtube.com".to_string()],
                    query_contains: vec!["v=".to_string()],
                    target: Target::CustomCommand {
                        id: "mpv".to_string(),
                    },
                    ..Default::default()
                },
            ],
        };

        let d1 = route_url("https://github.com/acme-corp/core", &cfg, &disc);
        assert_eq!(d1.matched_rule_name.as_deref(), Some("Acme GitHub"));
        assert_eq!(
            d1.plan,
            LaunchPlan::DirectCommand {
                program: "firefox".to_string(),
                args: vec![
                    "--profile".to_string(),
                    "/home/u/.config/mozilla/firefox/bbb22222.Profile 1".to_string(),
                    "https://github.com/acme-corp/core".to_string(),
                ],
            }
        );

        let d2 = route_url("https://github.com/other/repo", &cfg, &disc);
        assert_eq!(d2.matched_rule_id, None);
        assert_eq!(d2.target_label, "Firefox: personal");

        let d3 = route_url("https://www.youtube.com/watch?v=abc", &cfg, &disc);
        assert_eq!(
            d3.plan,
            LaunchPlan::DirectCommand {
                program: "mpv".to_string(),
                args: vec!["https://www.youtube.com/watch?v=abc".to_string()],
            }
        );
    }

    #[test]
    fn desktop_exec_expansion_unquotes_and_expands_u() {
        let (prog, args) =
            expand_desktop_exec("\"/usr/bin/chromium\" --new-window %U %i", "https://a.test")
                .unwrap();
        assert_eq!(prog, "/usr/bin/chromium");
        assert_eq!(args, vec!["--new-window", "https://a.test"]);
    }

    #[test]
    fn invalid_regex_does_not_match_or_panic() {
        let disc = sample_discovered();
        let cfg = Config {
            rules: vec![Rule {
                id: "bad".to_string(),
                name: "Bad Regex".to_string(),
                enabled: true,
                url_regex: "[unclosed".to_string(),
                target: Target::Picker,
                ..Default::default()
            }],
            ..Config::default_for_discovered(&disc)
        };
        let d = route_url("https://example.com", &cfg, &disc);
        assert_eq!(d.matched_rule_id, None);
    }
}
