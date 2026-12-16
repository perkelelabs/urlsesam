use std::io;
use std::process::Command;

pub const APP_ID: &str = "io.github.perkelelabs.UrlSesam";
pub const DESKTOP_ID: &str = "io.github.perkelelabs.UrlSesam.desktop";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultBrowserStatus {
    pub current: Option<String>,
    pub is_urlsesam: bool,
}

pub fn default_browser_status() -> DefaultBrowserStatus {
    let current = query_xdg_settings_browser()
        .or_else(|| query_xdg_mime("x-scheme-handler/https"))
        .or_else(|| query_xdg_mime("x-scheme-handler/http"));

    let is_urlsesam = current.as_deref() == Some(DESKTOP_ID);
    DefaultBrowserStatus {
        current,
        is_urlsesam,
    }
}

fn query_xdg_settings_browser() -> Option<String> {
    let out = Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn query_xdg_mime(mime: &str) -> Option<String> {
    let out = Command::new("xdg-mime")
        .args(["query", "default", mime])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn set_as_default() -> io::Result<()> {
    set_default_browser(DESKTOP_ID)
}

pub fn set_default_browser(desktop_id: &str) -> io::Result<()> {
    let st1 = Command::new("xdg-settings")
        .args(["set", "default-web-browser", desktop_id])
        .status()?;
    if !st1.success() {
        return Err(io::Error::other(format!(
            "xdg-settings set default-web-browser {desktop_id} failed"
        )));
    }

    let st2 = Command::new("xdg-mime")
        .args([
            "default",
            desktop_id,
            "x-scheme-handler/http",
            "x-scheme-handler/https",
        ])
        .status()?;
    if !st2.success() {
        return Err(io::Error::other(format!(
            "xdg-mime default {desktop_id} failed"
        )));
    }

    // Read back to verify.
    let status = default_browser_status();
    if status.current.as_deref() != Some(desktop_id) {
        return Err(io::Error::other(format!(
            "default browser readback mismatch: expected {desktop_id}, got {:?}",
            status.current
        )));
    }
    Ok(())
}
