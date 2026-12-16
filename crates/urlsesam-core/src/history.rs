use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const MAX_HISTORY_ENTRIES: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub timestamp_unix: u64,
    pub original_url: String,
    pub final_url: String,
    pub host: String,
    pub matched_rule: Option<String>,
    pub target_label: String,
}

pub fn history_path() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_STATE_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("urlsesam").join("history.jsonl");
    }
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home)
        .join(".local")
        .join("state")
        .join("urlsesam")
        .join("history.jsonl")
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn append_history(entry: &HistoryEntry) -> io::Result<()> {
    append_history_to(&history_path(), entry, MAX_HISTORY_ENTRIES)
}

pub fn append_history_to(path: &Path, entry: &HistoryEntry, max_entries: usize) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let line =
        serde_json::to_string(entry).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

    {
        let mut f = OpenOptions::new().create(true).append(true).open(path)?;
        writeln!(f, "{line}")?;
    }

    // Trim if file grows significantly beyond cap so reads stay instantaneous.
    if let Ok(raw) = fs::read_to_string(path) {
        let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
        if lines.len() > max_entries + 20 {
            let start = lines.len().saturating_sub(max_entries);
            let trimmed = format!("{}\n", lines[start..].join("\n"));
            let tmp = path.with_extension("jsonl.tmp");
            fs::write(&tmp, trimmed)?;
            fs::rename(&tmp, path)?;
        }
    }

    Ok(())
}

pub fn load_history() -> Vec<HistoryEntry> {
    load_history_from(&history_path(), MAX_HISTORY_ENTRIES)
}

pub fn load_history_from(path: &Path, max_entries: usize) -> Vec<HistoryEntry> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut entries: Vec<HistoryEntry> = raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<HistoryEntry>(l).ok())
        .collect();
    if entries.len() > max_entries {
        entries.drain(0..(entries.len() - max_entries));
    }
    entries.reverse();
    entries
}

pub fn clear_history() -> io::Result<()> {
    clear_history_at(&history_path())
}

pub fn clear_history_at(path: &Path) -> io::Result<()> {
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_appends_loads_newest_first_and_trims() {
        let dir = std::env::temp_dir().join(format!("urlsesam-hist-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("history.jsonl");

        for i in 0..35u64 {
            let entry = HistoryEntry {
                timestamp_unix: i,
                original_url: format!("https://example.com/{i}"),
                final_url: format!("https://example.com/{i}"),
                host: "example.com".to_string(),
                matched_rule: None,
                target_label: "Firefox: gmail".to_string(),
            };
            append_history_to(&path, &entry, 10).unwrap();
        }

        let loaded = load_history_from(&path, 10);
        assert_eq!(loaded.len(), 10);
        assert_eq!(loaded[0].timestamp_unix, 34);
        assert_eq!(loaded[9].timestamp_unix, 25);

        clear_history_at(&path).unwrap();
        assert!(load_history_from(&path, 10).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
