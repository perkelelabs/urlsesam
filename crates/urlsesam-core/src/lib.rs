pub mod activation;
pub mod config;
pub mod discover;
pub mod history;
pub mod router;
pub mod system;
pub mod url_clean;

pub use activation::{
    DESKTOP_STARTUP_ID_ENV, XDG_ACTIVATION_TOKEN_ENV, mint_missing_activation_token,
};

pub use config::{Config, CustomTarget, Rule, Target, UrlProcessing};
pub use discover::{
    ChromiumProfileInfo, DesktopBrowserInfo, DiscoveredTargets, FirefoxProfileInfo, TargetOption,
    discover_all, resolve_target_options,
};
pub use history::{HistoryEntry, append_history, clear_history, load_history};
pub use router::{LaunchPlan, RouteDecision, URLSESAM_DEPTH_ENV, current_depth, route_url};
pub use system::{
    APP_ID, DESKTOP_ID, DefaultBrowserStatus, default_browser_status, set_as_default,
    set_default_browser,
};
