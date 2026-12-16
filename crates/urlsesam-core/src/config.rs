use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::discover::DiscoveredTargets;

pub const CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub url_processing: UrlProcessing,
    pub default_target: Target,
    pub custom_targets: Vec<CustomTarget>,
    pub rules: Vec<Rule>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            url_processing: UrlProcessing::default(),
            default_target: Target::Picker,
            custom_targets: Vec::new(),
            rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UrlProcessing {
    pub unwrap_redirects: bool,
    pub strip_tracking: bool,
    pub record_history: bool,
}

impl Default for UrlProcessing {
    fn default() -> Self {
        Self {
            unwrap_redirects: true,
            strip_tracking: false,
            record_history: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    FirefoxProfile {
        profile: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        installation: Option<String>,
        #[serde(default)]
        new_window: bool,
    },
    ChromiumProfile {
        browser_id: String,
        profile_dir: String,
        #[serde(default)]
        new_window: bool,
    },
    Browser {
        desktop_id: String,
    },
    CustomCommand {
        id: String,
    },
    Picker,
}

impl Target {
    pub fn label(&self) -> String {
        match self {
            Target::FirefoxProfile { profile, .. } => format!("Firefox: {profile}"),
            Target::ChromiumProfile {
                browser_id,
                profile_dir,
                ..
            } => format!("{browser_id}: {profile_dir}"),
            Target::Browser { desktop_id } => desktop_id.clone(),
            Target::CustomCommand { id } => format!("Command: {id}"),
            Target::Picker => "Ask every time (Picker)".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomTarget {
    pub id: String,
    pub label: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub hosts: Vec<String>,
    pub path_prefixes: Vec<String>,
    pub query_contains: Vec<String>,
    pub url_regex: String,
    pub target: Target,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            enabled: true,
            hosts: Vec::new(),
            path_prefixes: Vec::new(),
            query_contains: Vec::new(),
            url_regex: String::new(),
            target: Target::Picker,
        }
    }
}

pub fn config_path() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("urlsesam").join("config.toml");
    }
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home)
        .join(".config")
        .join("urlsesam")
        .join("config.toml")
}

impl Config {
    pub fn default_for_discovered(discovered: &DiscoveredTargets) -> Self {
        let default_target = if let Some(ff) = discovered
            .firefox_profiles
            .iter()
            .find(|p| p.is_default)
            .or_else(|| discovered.firefox_profiles.first())
        {
            Target::FirefoxProfile {
                profile: ff.name.clone(),
                installation: Some(ff.installation_id.clone()),
                new_window: false,
            }
        } else if let Some(ch) = discovered.chromium_profiles.first() {
            Target::ChromiumProfile {
                browser_id: ch.browser_id.clone(),
                profile_dir: ch.profile_dir.clone(),
                new_window: false,
            }
        } else if let Some(b) = discovered.browsers.first() {
            Target::Browser {
                desktop_id: b.desktop_id.clone(),
            }
        } else {
            Target::Picker
        };

        Self {
            version: CONFIG_VERSION,
            url_processing: UrlProcessing::default(),
            default_target,
            custom_targets: Vec::new(),
            rules: Vec::new(),
        }
    }

    pub fn load_or_default(discovered: &DiscoveredTargets) -> io::Result<Self> {
        let path = config_path();
        if !path.exists() {
            return Ok(Self::default_for_discovered(discovered));
        }
        Self::load_from(&path)
    }

    pub fn load_from(path: &Path) -> io::Result<Self> {
        let content = fs::read_to_string(path)?;
        toml::from_str(&content).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    pub fn save(&self) -> io::Result<()> {
        self.save_to(&config_path())
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let tmp_name = format!(
            ".{}.tmp.{}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("config.toml"),
            std::process::id()
        );
        let tmp_path = path.with_file_name(tmp_name);
        fs::write(&tmp_path, body)?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    }
}

pub fn generate_id(prefix: &str) -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{prefix}-{nanos:x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip_toml() {
        let cfg = Config {
            version: 1,
            url_processing: UrlProcessing {
                unwrap_redirects: true,
                strip_tracking: true,
                record_history: false,
            },
            default_target: Target::FirefoxProfile {
                profile: "personal".to_string(),
                installation: Some("firefox".to_string()),
                new_window: false,
            },
            custom_targets: vec![CustomTarget {
                id: "mpv".to_string(),
                label: "Open in MPV".to_string(),
                program: "mpv".to_string(),
                args: vec!["--no-terminal".to_string(), "{url}".to_string()],
            }],
            rules: vec![Rule {
                id: "r1".to_string(),
                name: "Acme GitHub".to_string(),
                enabled: true,
                hosts: vec!["github.com".to_string()],
                path_prefixes: vec!["/acme-".to_string()],
                query_contains: vec![],
                url_regex: String::new(),
                target: Target::FirefoxProfile {
                    profile: "work".to_string(),
                    installation: None,
                    new_window: false,
                },
            }],
        };

        let raw = toml::to_string_pretty(&cfg).expect("serialize");
        let parsed: Config = toml::from_str(&raw).expect("deserialize");
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn atomic_save_and_load() {
        let dir = std::env::temp_dir().join(format!("urlsesam-cfg-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("nested").join("config.toml");
        let cfg = Config::default();
        cfg.save_to(&path).expect("save");
        let loaded = Config::load_from(&path).expect("load");
        assert_eq!(cfg, loaded);
        let _ = fs::remove_dir_all(&dir);
    }
}
