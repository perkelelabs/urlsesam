use url::Url;

use crate::config::UrlProcessing;

const MAX_UNWRAP_HOPS: usize = 3;

const TRACKING_EXACT: &[&str] = &[
    "fbclid", "gclid", "gbraid", "wbraid", "mc_cid", "mc_eid", "igshid",
];

pub fn clean_url(raw: &str, opts: &UrlProcessing) -> String {
    let mut current = raw.trim().to_string();
    if current.is_empty() {
        return current;
    }

    if opts.unwrap_redirects {
        for _ in 0..MAX_UNWRAP_HOPS {
            let Some(next) = unwrap_single_hop(&current) else {
                break;
            };
            if next == current {
                break;
            }
            current = next;
        }
    }

    if opts.strip_tracking
        && let Some(stripped) = strip_tracking_params(&current)
    {
        current = stripped;
    }

    current
}

fn unwrap_single_hop(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    let path = parsed.path();

    let target_key =
        if (host == "google.com" || host == "www.google.com" || host.starts_with("www.google."))
            && path == "/url"
        {
            Some(&["q", "url"][..])
        } else if (host == "l.facebook.com" || host == "lm.facebook.com") && path == "/l.php" {
            Some(&["u"][..])
        } else if (host == "youtube.com" || host == "www.youtube.com") && path == "/redirect" {
            Some(&["q"][..])
        } else if host.ends_with(".safelinks.protection.outlook.com")
            || ((host == "slack-redir.net" || host == "www.slack-redir.net") && path == "/link")
        {
            Some(&["url"][..])
        } else {
            None
        }?;

    for (k, v) in parsed.query_pairs() {
        if target_key.iter().any(|candidate| *candidate == k) && is_http_or_https(&v) {
            return Some(v.into_owned());
        }
    }
    None
}

fn is_http_or_https(candidate: &str) -> bool {
    let Ok(parsed) = Url::parse(candidate) else {
        return false;
    };
    matches!(parsed.scheme(), "http" | "https")
}

fn strip_tracking_params(raw: &str) -> Option<String> {
    let mut parsed = Url::parse(raw).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }

    let pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(k, _)| !is_tracking_param(k))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    parsed.query()?;

    if pairs.is_empty() {
        parsed.set_query(None);
    } else {
        let mut ser = parsed.query_pairs_mut();
        ser.clear();
        for (k, v) in &pairs {
            ser.append_pair(k, v);
        }
    }
    Some(parsed.into())
}

fn is_tracking_param(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower.starts_with("utm_") || TRACKING_EXACT.contains(&lower.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwraps_slack_google_and_safelinks_redirects() {
        let opts = UrlProcessing {
            unwrap_redirects: true,
            strip_tracking: false,
            record_history: true,
        };

        let slack = "https://slack-redir.net/link?url=https%3A%2F%2Fgithub.com%2Facme-corp%2Fapp";
        assert_eq!(clean_url(slack, &opts), "https://github.com/acme-corp/app");

        let nested = "https://www.google.com/url?q=https%3A%2F%2Fl.facebook.com%2Fl.php%3Fu%3Dhttps%253A%252F%252Fexample.com%252Fpost";
        assert_eq!(clean_url(nested, &opts), "https://example.com/post");

        let outlook = "https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fdocs.acme.com%2Fguide&data=123";
        assert_eq!(clean_url(outlook, &opts), "https://docs.acme.com/guide");
    }

    #[test]
    fn rejects_non_http_redirect_targets() {
        let opts = UrlProcessing {
            unwrap_redirects: true,
            strip_tracking: false,
            record_history: true,
        };
        let js = "https://www.google.com/url?q=javascript%3Aalert(1)";
        assert_eq!(clean_url(js, &opts), js);
    }

    #[test]
    fn strips_tracking_but_preserves_other_params_and_fragment() {
        let opts = UrlProcessing {
            unwrap_redirects: false,
            strip_tracking: true,
            record_history: true,
        };
        let u = "https://example.com/path?utm_source=slack&id=42&fbclid=abc&utm_medium=chat#top";
        assert_eq!(clean_url(u, &opts), "https://example.com/path?id=42#top");

        let only_tracking = "https://example.com/path?utm_campaign=x&gclid=y#sec";
        assert_eq!(
            clean_url(only_tracking, &opts),
            "https://example.com/path#sec"
        );
    }

    #[test]
    fn leaves_local_paths_intact() {
        let opts = UrlProcessing::default();
        assert_eq!(clean_url("/tmp/test.html", &opts), "/tmp/test.html");
        assert_eq!(
            clean_url("file:///tmp/test.html", &opts),
            "file:///tmp/test.html"
        );
    }
}
