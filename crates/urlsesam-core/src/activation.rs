use std::env;
use std::io;
use std::process::{Command, Stdio};

use serde_json::Value;

pub const XDG_ACTIVATION_TOKEN_ENV: &str = "XDG_ACTIVATION_TOKEN";
pub const DESKTOP_STARTUP_ID_ENV: &str = "DESKTOP_STARTUP_ID";

pub const GNOME_SHELL_DEST: &str = "org.gnome.Shell";
pub const EXTENSION_OBJECT_PATH: &str = "/io/github/perkelelabs/UrlSesam";
pub const EXTENSION_INTERFACE: &str = "io.github.perkelelabs.UrlSesam";
pub const EXTENSION_METHOD: &str = "RequestActivationToken";

/// Return `true` when an activation token string is present and non-whitespace.
pub fn has_activation_token(token: Option<&str>) -> bool {
    token.is_some_and(|t| !t.trim().is_empty())
}

/// Parse a `busctl --json=short call` response like `{"type":"s","data":["..."]}`.
pub fn parse_busctl_json_token(stdout: &str) -> Option<String> {
    let val: Value = serde_json::from_str(stdout.trim()).ok()?;
    let raw = val.get("data")?.as_array()?.first()?.as_str()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Parse a `gdbus call` GVariant 1-tuple response like `('token',)` or `("token",)`.
pub fn parse_gdbus_string_tuple(stdout: &str) -> Option<String> {
    let trimmed = stdout.trim();
    let inner = trimmed.strip_prefix('(')?.strip_suffix(')')?.trim();
    let inner = inner.strip_suffix(',')?.trim();
    if inner.len() < 2 {
        return None;
    }
    let quote = inner.as_bytes()[0];
    if (quote != b'\'' && quote != b'"') || inner.as_bytes()[inner.len() - 1] != quote {
        return None;
    }
    let body = &inner[1..inner.len() - 1];
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('\'') => out.push('\''),
                Some('"') => out.push('"'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    let trimmed_out = out.trim();
    if trimmed_out.is_empty() {
        None
    } else {
        Some(trimmed_out.to_string())
    }
}

/// Resolve a fallback activation token using `requester` only when on Wayland
/// and no `XDG_ACTIVATION_TOKEN` is already set.
pub fn resolve_activation_token_with<F>(
    existing_xdg: Option<&str>,
    is_wayland: bool,
    requester: F,
) -> Option<String>
where
    F: FnOnce() -> Option<String>,
{
    if has_activation_token(existing_xdg) || !is_wayland {
        return None;
    }
    let token = requester()?;
    let trimmed = token.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn is_wayland_session() -> bool {
    if env::var("WAYLAND_DISPLAY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        return true;
    }
    env::var("XDG_SESSION_TYPE")
        .map(|v| v.trim().eq_ignore_ascii_case("wayland"))
        .unwrap_or(false)
}

/// Mint a fresh Wayland activation token via the optional GNOME Shell helper
/// when `XDG_ACTIVATION_TOKEN` is missing in the current environment.
pub fn mint_missing_activation_token() -> Option<String> {
    let existing = env::var(XDG_ACTIVATION_TOKEN_ENV).ok();
    resolve_activation_token_with(
        existing.as_deref(),
        is_wayland_session(),
        request_token_from_gnome_shell,
    )
}

fn request_token_from_gnome_shell() -> Option<String> {
    let busctl_res = Command::new("busctl")
        .args([
            "--user",
            "--timeout=1",
            "--json=short",
            "call",
            GNOME_SHELL_DEST,
            EXTENSION_OBJECT_PATH,
            EXTENSION_INTERFACE,
            EXTENSION_METHOD,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();

    match busctl_res {
        Ok(output) => {
            if !output.status.success() {
                return None;
            }
            let stdout = String::from_utf8_lossy(&output.stdout);
            return parse_busctl_json_token(&stdout);
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return None,
    }

    let gdbus_res = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--timeout",
            "1",
            "--dest",
            GNOME_SHELL_DEST,
            "--object-path",
            EXTENSION_OBJECT_PATH,
            "--method",
            &format!("{EXTENSION_INTERFACE}.{EXTENSION_METHOD}"),
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;

    if !gdbus_res.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&gdbus_res.stdout);
    parse_gdbus_string_tuple(&stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_token_presence_checks_non_whitespace() {
        assert!(!has_activation_token(None));
        assert!(!has_activation_token(Some("")));
        assert!(!has_activation_token(Some("   \t\n ")));
        assert!(has_activation_token(Some("abc-123")));
    }

    #[test]
    fn parses_busctl_json_token() {
        assert_eq!(
            parse_busctl_json_token(r#"{"type":"s","data":["tok-42"]}"#).as_deref(),
            Some("tok-42")
        );
        assert_eq!(
            parse_busctl_json_token("{\"type\":\"s\",\"data\":[\"  tok-99  \"]}\n").as_deref(),
            Some("tok-99")
        );
        assert_eq!(parse_busctl_json_token(r#"{"type":"s","data":[""]}"#), None);
        assert_eq!(parse_busctl_json_token("not json"), None);
    }

    #[test]
    fn parses_gdbus_string_tuple() {
        assert_eq!(
            parse_gdbus_string_tuple("('xdg-token-1',)\n").as_deref(),
            Some("xdg-token-1")
        );
        assert_eq!(
            parse_gdbus_string_tuple("(\"xdg-token-2\",)").as_deref(),
            Some("xdg-token-2")
        );
        assert_eq!(
            parse_gdbus_string_tuple(r#"('a\'b\\c\"d',)"#).as_deref(),
            Some(r#"a'b\c"d"#)
        );
        assert_eq!(parse_gdbus_string_tuple("('',)"), None);
        assert_eq!(parse_gdbus_string_tuple("('   ',)"), None);
        assert_eq!(parse_gdbus_string_tuple("invalid"), None);
    }

    #[test]
    fn resolve_skips_requester_when_token_exists_or_not_wayland() {
        let mut called = false;
        let res = resolve_activation_token_with(Some("existing"), true, || {
            called = true;
            Some("fresh".to_string())
        });
        assert_eq!(res, None);
        assert!(!called);

        let res_x11 = resolve_activation_token_with(None, false, || {
            called = true;
            Some("fresh".to_string())
        });
        assert_eq!(res_x11, None);
        assert!(!called);
    }

    #[test]
    fn resolve_calls_requester_on_wayland_when_missing_or_empty() {
        let mut calls = 0;
        let res = resolve_activation_token_with(Some("   "), true, || {
            calls += 1;
            Some("  fresh-token  ".to_string())
        });
        assert_eq!(calls, 1);
        assert_eq!(res.as_deref(), Some("fresh-token"));

        let res_empty = resolve_activation_token_with(None, true, || Some("  ".to_string()));
        assert_eq!(res_empty, None);
    }
}
