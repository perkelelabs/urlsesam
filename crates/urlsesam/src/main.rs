use std::env;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use urlsesam_core::activation::{
    DESKTOP_STARTUP_ID_ENV, XDG_ACTIVATION_TOKEN_ENV, mint_missing_activation_token,
};
use urlsesam_core::config::{Config, config_path};
use urlsesam_core::discover::{discover_all, resolve_target_options};
use urlsesam_core::history::{HistoryEntry, append_history, now_unix};
use urlsesam_core::router::{
    LaunchPlan, URLSESAM_DEPTH_ENV, current_depth, fallback_non_self_plan, normalize_input_url,
    route_url,
};
use urlsesam_core::system::{default_browser_status, set_as_default, set_default_browser};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        return exec_app(&[]);
    }

    match args[0].as_str() {
        "-h" | "--help" | "help" => {
            print_help();
            ExitCode::SUCCESS
        }
        "-V" | "--version" | "version" => {
            println!("urlsesam {VERSION}");
            ExitCode::SUCCESS
        }
        "gui" => exec_app(&args[1..]),
        "open" => {
            let Some(url) = args.get(1) else {
                eprintln!("urlsesam: missing URL argument for 'open'");
                return ExitCode::from(2);
            };
            cmd_open(url)
        }
        "test" => {
            let Some(url) = args.get(1) else {
                eprintln!("urlsesam: missing URL argument for 'test'");
                return ExitCode::from(2);
            };
            cmd_test(url)
        }
        "pick" => {
            let Some(url) = args.get(1) else {
                eprintln!("urlsesam: missing URL argument for 'pick'");
                return ExitCode::from(2);
            };
            exec_app(&["--pick".to_string(), url.clone()])
        }
        "list-targets" => cmd_list_targets(),
        "status" => cmd_status(),
        "set-default" => match set_as_default() {
            Ok(()) => {
                println!("URLSesam is now the default web browser.");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("urlsesam: failed to set default browser: {e}");
                ExitCode::FAILURE
            }
        },
        "unset-default" => cmd_unset_default(args.get(1).map(String::as_str)),
        first if !first.starts_with('-') => cmd_open(first),
        other => {
            eprintln!("urlsesam: unknown option or command '{other}'");
            print_help();
            ExitCode::from(2)
        }
    }
}

fn print_help() {
    println!(
        "urlsesam {VERSION} - Route URLs to the right browser or Firefox profile\n\n\
         USAGE:\n  \
         urlsesam                     Open settings and rules GUI\n  \
         urlsesam <URL>               Route and open URL\n  \
         urlsesam open <URL>          Route and open URL\n  \
         urlsesam test <URL>          Dry-run rule matching and print command\n  \
         urlsesam pick <URL>          Open quick target picker for URL\n  \
         urlsesam list-targets        List discovered profiles and browsers\n  \
         urlsesam status              Show default browser and config status\n  \
         urlsesam set-default         Set URLSesam as the system default browser\n  \
         urlsesam unset-default [ID]  Restore another browser as default"
    );
}

fn find_app_binary() -> PathBuf {
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("urlsesam-app");
        if sibling.is_file() {
            return sibling;
        }
    }
    PathBuf::from("urlsesam-app")
}

fn apply_missing_activation_token(cmd: &mut Command) {
    if let Some(token) = mint_missing_activation_token() {
        cmd.env(XDG_ACTIVATION_TOKEN_ENV, &token)
            .env(DESKTOP_STARTUP_ID_ENV, &token);
    }
}

fn exec_app(args: &[String]) -> ExitCode {
    let bin = find_app_binary();
    let mut cmd = Command::new(&bin);
    cmd.args(args);
    apply_missing_activation_token(&mut cmd);
    let err = cmd.exec();
    eprintln!("urlsesam: failed to launch {}: {err}", bin.display());
    ExitCode::FAILURE
}

fn cmd_open(raw_url: &str) -> ExitCode {
    let discovered = discover_all();
    let config = match Config::load_or_default(&discovered) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("urlsesam: config error ({e}); using defaults");
            Config::default_for_discovered(&discovered)
        }
    };

    let depth = current_depth();
    if depth >= 1 {
        let normalized = normalize_input_url(raw_url);
        eprintln!("urlsesam: loop guard triggered ({URLSESAM_DEPTH_ENV}={depth}); bypassing rules");
        if let Some(LaunchPlan::DirectCommand { program, args }) =
            fallback_non_self_plan(&normalized, &discovered)
        {
            return exec_direct(&program, &args, depth + 1);
        }
        eprintln!("urlsesam: no fallback browser available");
        return ExitCode::FAILURE;
    }

    let decision = route_url(raw_url, &config, &discovered);
    if let Some(ref warn) = decision.warning {
        eprintln!("urlsesam: {warn}");
    }

    if config.url_processing.record_history {
        let entry = HistoryEntry {
            timestamp_unix: now_unix(),
            original_url: decision.original_url.clone(),
            final_url: decision.final_url.clone(),
            host: decision.host.clone(),
            matched_rule: decision.matched_rule_name.clone(),
            target_label: decision.target_label.clone(),
        };
        if let Err(e) = append_history(&entry) {
            eprintln!("urlsesam: failed to write history: {e}");
        }
    }

    match decision.plan {
        LaunchPlan::OpenPicker { url } => exec_app(&["--pick".to_string(), url]),
        LaunchPlan::DirectCommand { program, args } => exec_direct(&program, &args, depth + 1),
    }
}

fn exec_direct(program: &str, args: &[String], next_depth: u32) -> ExitCode {
    // Set URLSESAM_DEPTH and preserve or mint Wayland activation tokens for foreground focus.
    let mut cmd = Command::new(program);
    cmd.args(args)
        .env(URLSESAM_DEPTH_ENV, next_depth.to_string());
    apply_missing_activation_token(&mut cmd);
    let err = cmd.exec();
    eprintln!("urlsesam: failed to execute '{program}': {err}");
    ExitCode::FAILURE
}

fn cmd_test(raw_url: &str) -> ExitCode {
    let discovered = discover_all();
    let config = match Config::load_or_default(&discovered) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("urlsesam: config error ({e}); using defaults");
            Config::default_for_discovered(&discovered)
        }
    };

    let decision = route_url(raw_url, &config, &discovered);
    println!("Original URL : {}", decision.original_url);
    println!("Final URL    : {}", decision.final_url);
    println!(
        "Matched Rule : {}",
        decision.matched_rule_name.as_deref().unwrap_or("(Default)")
    );
    println!("Target       : {}", decision.target_label);
    match &decision.plan {
        LaunchPlan::DirectCommand { program, args } => {
            println!("Command      : {} {}", program, format_argv(args));
        }
        LaunchPlan::OpenPicker { url } => {
            println!("Command      : urlsesam-app --pick {}", shell_quote(url));
        }
    }
    if let Some(warn) = decision.warning {
        println!("Warning      : {warn}");
    }
    ExitCode::SUCCESS
}

fn format_argv(args: &[String]) -> String {
    args.iter()
        .map(|a| shell_quote(a))
        .collect::<Vec<_>>()
        .join(" ")
}

fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._/:=@+".contains(&b))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn cmd_list_targets() -> ExitCode {
    let discovered = discover_all();
    let config = Config::load_or_default(&discovered).unwrap_or_default();

    println!("Firefox Profiles ({}):", discovered.firefox_profiles.len());
    for p in &discovered.firefox_profiles {
        let def_tag = if p.is_default { " [default]" } else { "" };
        println!(
            "  - {} ({}){def_tag} -> {}",
            p.name,
            p.installation_label,
            p.abs_path.display()
        );
    }

    println!(
        "\nChromium Profiles ({}):",
        discovered.chromium_profiles.len()
    );
    for p in &discovered.chromium_profiles {
        println!(
            "  - {}: {} (dir={})",
            p.browser_label, p.display_name, p.profile_dir
        );
    }

    println!("\nDesktop Browsers ({}):", discovered.browsers.len());
    for b in &discovered.browsers {
        println!("  - {} ({})", b.name, b.desktop_id);
    }

    println!("\nCustom Commands ({}):", config.custom_targets.len());
    for c in &config.custom_targets {
        println!(
            "  - {} [id={}] -> {} {}",
            c.label,
            c.id,
            c.program,
            c.args.join(" ")
        );
    }

    let _ = resolve_target_options(&config, &discovered);
    ExitCode::SUCCESS
}

fn cmd_status() -> ExitCode {
    let discovered = discover_all();
    let cfg_path = config_path();
    let cfg_exists = cfg_path.is_file();
    let config = Config::load_or_default(&discovered)
        .unwrap_or_else(|_| Config::default_for_discovered(&discovered));
    let browser_status = default_browser_status();

    println!(
        "Default Browser : {}",
        browser_status.current.as_deref().unwrap_or("(unknown)")
    );
    println!("URLSesam Active : {}", browser_status.is_urlsesam);
    println!(
        "Config File     : {} ({})",
        cfg_path.display(),
        if cfg_exists {
            "present"
        } else {
            "not created yet"
        }
    );
    println!("Default Target  : {}", config.default_target.label());
    println!("Rules           : {}", config.rules.len());
    ExitCode::SUCCESS
}

fn cmd_unset_default(explicit_id: Option<&str>) -> ExitCode {
    let discovered = discover_all();
    let target_id = explicit_id
        .map(str::to_string)
        .or_else(|| {
            discovered
                .browsers
                .iter()
                .find(|b| b.desktop_id == "org.mozilla.firefox.desktop")
                .or_else(|| discovered.browsers.first())
                .map(|b| b.desktop_id.clone())
        })
        .unwrap_or_else(|| "org.mozilla.firefox.desktop".to_string());

    match set_default_browser(&target_id) {
        Ok(()) => {
            println!("Default web browser restored to {target_id}.");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("urlsesam: failed to set default browser to {target_id}: {e}");
            ExitCode::FAILURE
        }
    }
}
