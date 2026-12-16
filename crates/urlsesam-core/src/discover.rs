use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::config::{Config, Target};
use crate::system::DESKTOP_ID;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirefoxProfileInfo {
    pub installation_id: String,
    pub installation_label: String,
    pub binary: String,
    pub base_args: Vec<String>,
    pub name: String,
    pub dir_name: String,
    pub abs_path: PathBuf,
    pub avatar: Option<String>,
    pub theme_fg: Option<String>,
    pub theme_bg: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChromiumProfileInfo {
    pub browser_id: String,
    pub browser_label: String,
    pub binary: String,
    pub base_args: Vec<String>,
    pub profile_dir: String,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopBrowserInfo {
    pub desktop_id: String,
    pub name: String,
    pub exec: String,
    pub icon: Option<String>,
    pub source_path: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiscoveredTargets {
    pub firefox_profiles: Vec<FirefoxProfileInfo>,
    pub chromium_profiles: Vec<ChromiumProfileInfo>,
    pub browsers: Vec<DesktopBrowserInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetOption {
    pub target: Target,
    pub label: String,
    pub subtitle: String,
    pub color: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FirefoxInstallationSpec {
    pub id: String,
    pub label: String,
    pub binary: String,
    pub base_args: Vec<String>,
    pub roots: Vec<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct ChromiumBrowserSpec {
    pub id: String,
    pub label: String,
    pub binary: String,
    pub base_args: Vec<String>,
    pub config_dirs: Vec<PathBuf>,
}

fn home_dir() -> PathBuf {
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| "/tmp".to_string()))
}

fn config_root() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg);
    }
    home_dir().join(".config")
}

fn data_root() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_DATA_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg);
    }
    home_dir().join(".local").join("share")
}

pub fn discover_all() -> DiscoveredTargets {
    let home = home_dir();
    let cfg = config_root();
    let data = data_root();

    let ff_specs = default_firefox_specs(&home, &cfg);
    let ch_specs = default_chromium_specs(&home, &cfg);
    let app_dirs = default_desktop_dirs(&data);

    discover_with_specs(&ff_specs, &ch_specs, &app_dirs, &system_binary_checker)
}

fn default_firefox_specs(home: &Path, cfg: &Path) -> Vec<FirefoxInstallationSpec> {
    vec![
        FirefoxInstallationSpec {
            id: "firefox".to_string(),
            label: "Firefox".to_string(),
            binary: "firefox".to_string(),
            base_args: Vec::new(),
            roots: vec![
                cfg.join("mozilla").join("firefox"),
                home.join(".mozilla").join("firefox"),
            ],
        },
        FirefoxInstallationSpec {
            id: "firefox-nightly".to_string(),
            label: "Firefox Nightly".to_string(),
            binary: "firefox-nightly".to_string(),
            base_args: Vec::new(),
            roots: vec![
                cfg.join("mozilla").join("firefox"),
                home.join(".mozilla").join("firefox"),
            ],
        },
        FirefoxInstallationSpec {
            id: "firefox-flatpak".to_string(),
            label: "Firefox (Flatpak)".to_string(),
            binary: "flatpak".to_string(),
            base_args: vec!["run".to_string(), "org.mozilla.firefox".to_string()],
            roots: vec![
                home.join(".var/app/org.mozilla.firefox/config/mozilla/firefox"),
                home.join(".var/app/org.mozilla.firefox/.mozilla/firefox"),
            ],
        },
        FirefoxInstallationSpec {
            id: "librewolf".to_string(),
            label: "LibreWolf".to_string(),
            binary: "librewolf".to_string(),
            base_args: Vec::new(),
            roots: vec![
                home.join(".librewolf"),
                cfg.join("librewolf").join("librewolf"),
            ],
        },
        FirefoxInstallationSpec {
            id: "zen".to_string(),
            label: "Zen Browser".to_string(),
            binary: "zen-browser".to_string(),
            base_args: Vec::new(),
            roots: vec![home.join(".zen"), cfg.join("zen")],
        },
    ]
}

fn default_chromium_specs(home: &Path, cfg: &Path) -> Vec<ChromiumBrowserSpec> {
    vec![
        ChromiumBrowserSpec {
            id: "google-chrome".to_string(),
            label: "Google Chrome".to_string(),
            binary: "google-chrome".to_string(),
            base_args: Vec::new(),
            config_dirs: vec![cfg.join("google-chrome")],
        },
        ChromiumBrowserSpec {
            id: "chromium".to_string(),
            label: "Chromium".to_string(),
            binary: "chromium".to_string(),
            base_args: Vec::new(),
            config_dirs: vec![cfg.join("chromium")],
        },
        ChromiumBrowserSpec {
            id: "chromium-browser".to_string(),
            label: "Chromium".to_string(),
            binary: "chromium-browser".to_string(),
            base_args: Vec::new(),
            config_dirs: vec![cfg.join("chromium")],
        },
        ChromiumBrowserSpec {
            id: "brave".to_string(),
            label: "Brave".to_string(),
            binary: "brave-browser".to_string(),
            base_args: Vec::new(),
            config_dirs: vec![cfg.join("BraveSoftware").join("Brave-Browser")],
        },
        ChromiumBrowserSpec {
            id: "vivaldi".to_string(),
            label: "Vivaldi".to_string(),
            binary: "vivaldi".to_string(),
            base_args: Vec::new(),
            config_dirs: vec![cfg.join("vivaldi")],
        },
        ChromiumBrowserSpec {
            id: "microsoft-edge".to_string(),
            label: "Microsoft Edge".to_string(),
            binary: "microsoft-edge".to_string(),
            base_args: Vec::new(),
            config_dirs: vec![cfg.join("microsoft-edge")],
        },
        ChromiumBrowserSpec {
            id: "chrome-flatpak".to_string(),
            label: "Google Chrome (Flatpak)".to_string(),
            binary: "flatpak".to_string(),
            base_args: vec!["run".to_string(), "com.google.Chrome".to_string()],
            config_dirs: vec![home.join(".var/app/com.google.Chrome/config/google-chrome")],
        },
    ]
}

fn default_desktop_dirs(data: &Path) -> Vec<PathBuf> {
    vec![
        data.join("applications"),
        data.join("flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/usr/share/applications"),
    ]
}

fn system_binary_checker(binary: &str, base_args: &[String]) -> bool {
    if binary == "flatpak"
        && base_args.len() >= 2
        && base_args[0] == "run"
        && binary_exists_in_path("flatpak")
    {
        return Command::new("flatpak")
            .args(["info", &base_args[1]])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
    }
    binary_exists_in_path(binary)
}

fn binary_exists_in_path(name: &str) -> bool {
    let candidate = Path::new(name);
    if candidate.is_absolute() {
        return candidate.is_file();
    }
    let Some(paths) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&paths).any(|dir| dir.join(name).is_file())
}

pub fn discover_with_specs<F>(
    ff_specs: &[FirefoxInstallationSpec],
    ch_specs: &[ChromiumBrowserSpec],
    desktop_dirs: &[PathBuf],
    has_binary: &F,
) -> DiscoveredTargets
where
    F: Fn(&str, &[String]) -> bool,
{
    let mut firefox_profiles = Vec::new();
    let mut seen_ff_dirs: HashSet<(String, PathBuf)> = HashSet::new();

    for spec in ff_specs {
        if !has_binary(&spec.binary, &spec.base_args) {
            continue;
        }
        for root in &spec.roots {
            if !root.is_dir() {
                continue;
            }
            for profile in discover_firefox_root(spec, root) {
                let key = (spec.id.clone(), profile.abs_path.clone());
                if seen_ff_dirs.insert(key) {
                    firefox_profiles.push(profile);
                }
            }
        }
    }

    let mut chromium_profiles = Vec::new();
    let mut seen_ch: HashSet<(String, String)> = HashSet::new();
    for spec in ch_specs {
        if !has_binary(&spec.binary, &spec.base_args) {
            continue;
        }
        for dir in &spec.config_dirs {
            if !dir.is_dir() {
                continue;
            }
            for profile in discover_chromium_dir(spec, dir) {
                let key = (profile.browser_id.clone(), profile.profile_dir.clone());
                if seen_ch.insert(key) {
                    chromium_profiles.push(profile);
                }
            }
        }
    }

    let browsers = discover_desktop_browsers(desktop_dirs);

    DiscoveredTargets {
        firefox_profiles,
        chromium_profiles,
        browsers,
    }
}

#[derive(Debug, Default)]
struct IniData {
    store_ids: Vec<String>,
    install_defaults: HashSet<String>,
    legacy_profiles: Vec<LegacyIniProfile>,
}

#[derive(Debug, Default, Clone)]
struct LegacyIniProfile {
    name: String,
    path: String,
    is_relative: bool,
    is_default: bool,
    store_id: Option<String>,
}

fn parse_profiles_ini(content: &str) -> IniData {
    let mut data = IniData::default();
    let mut section = String::new();
    let mut current: Option<LegacyIniProfile> = None;

    let flush = |cur: Option<LegacyIniProfile>, out: &mut IniData| {
        if let Some(p) = cur {
            if let Some(ref sid) = p.store_id
                && !sid.is_empty()
            {
                out.store_ids.push(sid.clone());
            }
            if !p.path.is_empty() {
                out.legacy_profiles.push(p);
            }
        }
    };

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            flush(current.take(), &mut data);
            section = line[1..line.len() - 1].trim().to_string();
            if section.starts_with("Profile") {
                current = Some(LegacyIniProfile {
                    is_relative: true,
                    ..Default::default()
                });
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if section.starts_with("Install") && key == "Default" && !val.is_empty() {
            data.install_defaults.insert(val.to_string());
        } else if let Some(ref mut prof) = current {
            match key {
                "Name" => prof.name = val.to_string(),
                "Path" => prof.path = val.to_string(),
                "IsRelative" => prof.is_relative = val != "0",
                "Default" => prof.is_default = val == "1",
                "StoreID" => prof.store_id = Some(val.to_string()),
                _ => {}
            }
        }
    }
    flush(current, &mut data);
    data
}

pub fn discover_firefox_root(
    spec: &FirefoxInstallationSpec,
    root: &Path,
) -> Vec<FirefoxProfileInfo> {
    let ini_path = root.join("profiles.ini");
    let ini = fs::read_to_string(&ini_path)
        .map(|s| parse_profiles_ini(&s))
        .unwrap_or_default();

    let mut result = Vec::new();
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();

    // 1. Modern Firefox Profile Groups SQLite databases.
    let pg_dir = root.join("Profile Groups");
    if pg_dir.is_dir() {
        let mut db_candidates: Vec<PathBuf> = Vec::new();
        for sid in &ini.store_ids {
            let p = pg_dir.join(format!("{sid}.sqlite"));
            if p.is_file() {
                db_candidates.push(p);
            }
        }
        if let Ok(entries) = fs::read_dir(&pg_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("sqlite")
                    && !db_candidates.contains(&p)
                {
                    db_candidates.push(p);
                }
            }
        }

        for db_path in db_candidates {
            for row in read_profile_groups_db(&db_path) {
                let abs_path = root.join(&row.path);
                if !abs_path.is_dir() || !seen_paths.insert(abs_path.clone()) {
                    continue;
                }
                let is_default = ini.install_defaults.contains(&row.path)
                    || ini
                        .legacy_profiles
                        .iter()
                        .any(|lp| lp.path == row.path && lp.is_default);
                result.push(FirefoxProfileInfo {
                    installation_id: spec.id.clone(),
                    installation_label: spec.label.clone(),
                    binary: spec.binary.clone(),
                    base_args: spec.base_args.clone(),
                    name: row.name,
                    dir_name: row.path,
                    abs_path,
                    avatar: row.avatar,
                    theme_fg: row.theme_fg,
                    theme_bg: row.theme_bg,
                    is_default,
                });
            }
        }
    }

    // 2. Legacy profiles.ini entries not already covered by Profile Groups.
    // Ignore the bare placeholder `default` profile if a Profile Group already owns the
    // install default, unless its directory actually contains prefs/places or no Profile Groups exist.
    let has_group_profiles = !result.is_empty();
    for lp in &ini.legacy_profiles {
        let abs_path = if lp.is_relative {
            root.join(&lp.path)
        } else {
            PathBuf::from(&lp.path)
        };
        if !abs_path.is_dir() || seen_paths.contains(&abs_path) {
            continue;
        }
        if has_group_profiles
            && lp.name == "default"
            && !ini.install_defaults.contains(&lp.path)
            && !abs_path.join("prefs.js").is_file()
        {
            continue;
        }
        seen_paths.insert(abs_path.clone());
        let is_default = lp.is_default || ini.install_defaults.contains(&lp.path);
        let name = if lp.name.is_empty() {
            lp.path.clone()
        } else {
            lp.name.clone()
        };
        result.push(FirefoxProfileInfo {
            installation_id: spec.id.clone(),
            installation_label: spec.label.clone(),
            binary: spec.binary.clone(),
            base_args: spec.base_args.clone(),
            name,
            dir_name: lp.path.clone(),
            abs_path,
            avatar: None,
            theme_fg: None,
            theme_bg: None,
            is_default,
        });
    }

    result
}

#[derive(Debug)]
struct ProfileGroupRow {
    path: String,
    name: String,
    avatar: Option<String>,
    theme_fg: Option<String>,
    theme_bg: Option<String>,
}

fn read_profile_groups_db(db_path: &Path) -> Vec<ProfileGroupRow> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = Connection::open_with_flags(db_path, flags) else {
        return Vec::new();
    };
    let _ = conn.busy_timeout(Duration::from_millis(200));
    let Ok(mut stmt) =
        conn.prepare("SELECT path, name, avatar, themeFg, themeBg FROM Profiles ORDER BY id ASC")
    else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], |row| {
        Ok(ProfileGroupRow {
            path: row.get::<_, String>(0)?,
            name: row.get::<_, String>(1)?,
            avatar: row.get::<_, Option<String>>(2)?,
            theme_fg: row.get::<_, Option<String>>(3)?,
            theme_bg: row.get::<_, Option<String>>(4)?,
        })
    }) else {
        return Vec::new();
    };
    rows.flatten().collect()
}

pub fn discover_chromium_dir(
    spec: &ChromiumBrowserSpec,
    config_dir: &Path,
) -> Vec<ChromiumProfileInfo> {
    let local_state = config_dir.join("Local State");
    let mut profiles = Vec::new();

    if let Ok(content) = fs::read_to_string(&local_state)
        && let Ok(val) = serde_json::from_str::<Value>(&content)
        && let Some(cache) = val
            .get("profile")
            .and_then(|p| p.get("info_cache"))
            .and_then(|c| c.as_object())
    {
        for (dir_name, meta) in cache {
            if !config_dir.join(dir_name).is_dir() {
                continue;
            }
            let display_name = meta
                .get("name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(dir_name)
                .to_string();
            profiles.push(ChromiumProfileInfo {
                browser_id: spec.id.clone(),
                browser_label: spec.label.clone(),
                binary: spec.binary.clone(),
                base_args: spec.base_args.clone(),
                profile_dir: dir_name.clone(),
                display_name,
            });
        }
    }

    if profiles.is_empty() && config_dir.join("Default").is_dir() {
        profiles.push(ChromiumProfileInfo {
            browser_id: spec.id.clone(),
            browser_label: spec.label.clone(),
            binary: spec.binary.clone(),
            base_args: spec.base_args.clone(),
            profile_dir: "Default".to_string(),
            display_name: "Default".to_string(),
        });
    }

    profiles.sort_by(|a, b| a.display_name.cmp(&b.display_name));
    profiles
}

pub fn discover_desktop_browsers(dirs: &[PathBuf]) -> Vec<DesktopBrowserInfo> {
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut browsers = Vec::new();

    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let desktop_id = file_name.to_string();
            if desktop_id == DESKTOP_ID || !seen_ids.insert(desktop_id.clone()) {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(info) = parse_browser_desktop(&desktop_id, &path, &content) {
                browsers.push(info);
            }
        }
    }

    browsers.sort_by_key(|a| a.name.to_lowercase());
    browsers
}

fn parse_browser_desktop(
    desktop_id: &str,
    path: &Path,
    content: &str,
) -> Option<DesktopBrowserInfo> {
    let mut in_main_section = false;
    let mut entry_type = String::new();
    let mut name = String::new();
    let mut exec = String::new();
    let mut icon = None;
    let mut mime_types = String::new();
    let mut no_display = false;
    let mut hidden = false;

    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_main_section = line == "[Desktop Entry]";
            continue;
        }
        if !in_main_section {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "Type" => entry_type = v.trim().to_string(),
            "Name" if name.is_empty() => name = v.trim().to_string(),
            "Exec" => exec = v.trim().to_string(),
            "Icon" => icon = Some(v.trim().to_string()),
            "MimeType" => mime_types = v.trim().to_string(),
            "NoDisplay" => no_display = v.trim().eq_ignore_ascii_case("true"),
            "Hidden" => hidden = v.trim().eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    if entry_type != "Application" || no_display || hidden || exec.is_empty() || name.is_empty() {
        return None;
    }

    let handles_http = mime_types
        .split(';')
        .any(|m| m == "x-scheme-handler/http" || m == "x-scheme-handler/https");
    if !handles_http {
        return None;
    }

    // Strict self-exclusion so URLSesam never delegates back to itself.
    let exec_lower = exec.to_lowercase();
    if exec_lower.contains("urlsesam") || desktop_id.eq_ignore_ascii_case(DESKTOP_ID) {
        return None;
    }

    Some(DesktopBrowserInfo {
        desktop_id: desktop_id.to_string(),
        name,
        exec,
        icon,
        source_path: path.to_path_buf(),
    })
}

pub fn resolve_target_options(
    config: &Config,
    discovered: &DiscoveredTargets,
) -> Vec<TargetOption> {
    let mut out = Vec::new();
    let multiple_ff_installs = discovered
        .firefox_profiles
        .iter()
        .map(|p| p.installation_id.as_str())
        .collect::<HashSet<_>>()
        .len()
        > 1;

    for ff in &discovered.firefox_profiles {
        let label = if multiple_ff_installs {
            format!("{} ({})", ff.name, ff.installation_label)
        } else {
            format!("Firefox: {}", ff.name)
        };
        let mut subtitle = ff.dir_name.clone();
        if ff.is_default {
            subtitle.push_str(" (default profile)");
        }
        out.push(TargetOption {
            target: Target::FirefoxProfile {
                profile: ff.name.clone(),
                installation: Some(ff.installation_id.clone()),
                new_window: false,
            },
            label,
            subtitle,
            color: ff.theme_bg.clone(),
        });
    }

    for ch in &discovered.chromium_profiles {
        out.push(TargetOption {
            target: Target::ChromiumProfile {
                browser_id: ch.browser_id.clone(),
                profile_dir: ch.profile_dir.clone(),
                new_window: false,
            },
            label: format!("{}: {}", ch.browser_label, ch.display_name),
            subtitle: ch.profile_dir.clone(),
            color: None,
        });
    }

    for ct in &config.custom_targets {
        out.push(TargetOption {
            target: Target::CustomCommand { id: ct.id.clone() },
            label: ct.label.clone(),
            subtitle: format!("{} {}", ct.program, ct.args.join(" "))
                .trim()
                .to_string(),
            color: None,
        });
    }

    for br in &discovered.browsers {
        out.push(TargetOption {
            target: Target::Browser {
                desktop_id: br.desktop_id.clone(),
            },
            label: br.name.clone(),
            subtitle: br.desktop_id.clone(),
            color: None,
        });
    }

    out.push(TargetOption {
        target: Target::Picker,
        label: "Ask every time (Picker)".to_string(),
        subtitle: "Show quick target picker dialog".to_string(),
        color: None,
    });

    out
}

pub fn find_firefox_profile<'a>(
    discovered: &'a DiscoveredTargets,
    profile: &str,
    installation: Option<&str>,
) -> Option<&'a FirefoxProfileInfo> {
    let matches_install = |p: &FirefoxProfileInfo| match installation {
        Some(id) if !id.is_empty() => p.installation_id == id,
        _ => true,
    };

    discovered
        .firefox_profiles
        .iter()
        .find(|p| {
            matches_install(p)
                && (p.name.eq_ignore_ascii_case(profile)
                    || p.dir_name.eq_ignore_ascii_case(profile))
        })
        .or_else(|| {
            discovered.firefox_profiles.iter().find(|p| {
                p.name.eq_ignore_ascii_case(profile) || p.dir_name.eq_ignore_ascii_case(profile)
            })
        })
}

pub fn find_chromium_profile<'a>(
    discovered: &'a DiscoveredTargets,
    browser_id: &str,
    profile_dir: &str,
) -> Option<&'a ChromiumProfileInfo> {
    discovered
        .chromium_profiles
        .iter()
        .find(|p| p.browser_id == browser_id && p.profile_dir == profile_dir)
}

pub fn find_browser<'a>(
    discovered: &'a DiscoveredTargets,
    desktop_id: &str,
) -> Option<&'a DesktopBrowserInfo> {
    discovered
        .browsers
        .iter()
        .find(|b| b.desktop_id == desktop_id)
}

pub fn describe_target(
    target: &Target,
    config: &Config,
    discovered: &DiscoveredTargets,
) -> TargetOption {
    match target {
        Target::FirefoxProfile {
            profile,
            installation,
            ..
        } => {
            if let Some(ff) = find_firefox_profile(discovered, profile, installation.as_deref()) {
                return TargetOption {
                    target: target.clone(),
                    label: format!("Firefox: {}", ff.name),
                    subtitle: ff.dir_name.clone(),
                    color: ff.theme_bg.clone(),
                };
            }
        }
        Target::ChromiumProfile {
            browser_id,
            profile_dir,
            ..
        } => {
            if let Some(ch) = find_chromium_profile(discovered, browser_id, profile_dir) {
                return TargetOption {
                    target: target.clone(),
                    label: format!("{}: {}", ch.browser_label, ch.display_name),
                    subtitle: ch.profile_dir.clone(),
                    color: None,
                };
            }
        }
        Target::Browser { desktop_id } => {
            if let Some(br) = find_browser(discovered, desktop_id) {
                return TargetOption {
                    target: target.clone(),
                    label: br.name.clone(),
                    subtitle: br.desktop_id.clone(),
                    color: None,
                };
            }
        }
        Target::CustomCommand { id } => {
            if let Some(ct) = config.custom_targets.iter().find(|c| c.id == *id) {
                return TargetOption {
                    target: target.clone(),
                    label: ct.label.clone(),
                    subtitle: ct.program.clone(),
                    color: None,
                };
            }
        }
        Target::Picker => {}
    }

    TargetOption {
        target: target.clone(),
        label: target.label(),
        subtitle: String::new(),
        color: None,
    }
}

#[allow(dead_code)]
fn _unused_hashmap_anchor(_: &HashMap<String, String>) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("urlsesam-disc-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn discovers_firefox_profile_groups_sqlite_and_legacy() {
        let root = temp_dir("ff");
        fs::create_dir_all(root.join("aaa11111.default-release")).unwrap();
        fs::create_dir_all(root.join("bbb22222.Profile 1")).unwrap();
        fs::create_dir_all(root.join("ccc33333.default")).unwrap();
        fs::create_dir_all(root.join("legacy.extra")).unwrap();
        fs::create_dir_all(root.join("Profile Groups")).unwrap();

        fs::write(
            root.join("profiles.ini"),
            "[General]\nStartWithLastProfile=1\nVersion=2\n\n\
             [Profile0]\nName=default-release\nIsRelative=1\nPath=aaa11111.default-release\nStoreID=deadbeef\n\n\
             [Profile1]\nName=default\nIsRelative=1\nPath=ccc33333.default\nDefault=1\n\n\
             [Profile2]\nName=work-legacy\nIsRelative=1\nPath=legacy.extra\n\n\
             [InstallAABBCCDD11223344]\nDefault=aaa11111.default-release\nLocked=1\n",
        )
        .unwrap();

        let db_path = root.join("Profile Groups").join("deadbeef.sqlite");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute(
            "CREATE TABLE Profiles (id INTEGER PRIMARY KEY, path TEXT, name TEXT, avatar TEXT, themeId TEXT, themeFg TEXT, themeBg TEXT)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO Profiles (id, path, name, avatar, themeId, themeFg, themeBg) VALUES (1, 'aaa11111.default-release', 'personal', 'briefcase', 't1', 'rgb(193,214,230)', 'rgb(23,23,23)')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO Profiles (id, path, name, avatar, themeId, themeFg, themeBg) VALUES (2, 'bbb22222.Profile 1', 'work', 'star', 't2', 'rgb(235,244,245)', 'rgb(1,28,35)')",
            [],
        )
        .unwrap();
        drop(conn);

        let spec = FirefoxInstallationSpec {
            id: "firefox".to_string(),
            label: "Firefox".to_string(),
            binary: "firefox".to_string(),
            base_args: Vec::new(),
            roots: vec![root.clone()],
        };

        let profiles = discover_firefox_root(&spec, &root);
        let names: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["personal", "work", "work-legacy"]);
        assert!(profiles[0].is_default);
        assert_eq!(profiles[0].theme_bg.as_deref(), Some("rgb(23,23,23)"));
        assert!(!profiles[1].is_default);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn discovers_chromium_local_state_profiles() {
        let root = temp_dir("ch");
        fs::create_dir_all(root.join("Default")).unwrap();
        fs::create_dir_all(root.join("Profile 2")).unwrap();
        fs::write(
            root.join("Local State"),
            r#"{"profile":{"info_cache":{"Default":{"name":"Personal"},"Profile 2":{"name":"Work"}}}}"#,
        )
        .unwrap();

        let spec = ChromiumBrowserSpec {
            id: "google-chrome".to_string(),
            label: "Google Chrome".to_string(),
            binary: "google-chrome".to_string(),
            base_args: Vec::new(),
            config_dirs: vec![root.clone()],
        };

        let profiles = discover_chromium_dir(&spec, &root);
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].display_name, "Personal");
        assert_eq!(profiles[1].display_name, "Work");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn discovers_desktop_browsers_and_excludes_self() {
        let dir = temp_dir("desktop");
        fs::write(
            dir.join("org.mozilla.firefox.desktop"),
            "[Desktop Entry]\nType=Application\nName=Firefox\nExec=firefox %u\nIcon=firefox\nMimeType=text/html;x-scheme-handler/http;x-scheme-handler/https;\n",
        )
        .unwrap();
        fs::write(
            dir.join(DESKTOP_ID),
            "[Desktop Entry]\nType=Application\nName=URLSesam\nExec=/home/alice/.local/bin/urlsesam %u\nMimeType=x-scheme-handler/http;x-scheme-handler/https;\n",
        )
        .unwrap();
        fs::write(
            dir.join("hidden.desktop"),
            "[Desktop Entry]\nType=Application\nName=HiddenBrowser\nNoDisplay=true\nExec=hidden %u\nMimeType=x-scheme-handler/https;\n",
        )
        .unwrap();
        fs::write(
            dir.join("other-self.desktop"),
            "[Desktop Entry]\nType=Application\nName=Alias\nExec=urlsesam %u\nMimeType=x-scheme-handler/https;\n",
        )
        .unwrap();

        let browsers = discover_desktop_browsers(std::slice::from_ref(&dir));
        assert_eq!(browsers.len(), 1);
        assert_eq!(browsers[0].desktop_id, "org.mozilla.firefox.desktop");

        let _ = fs::remove_dir_all(&dir);
    }
}
