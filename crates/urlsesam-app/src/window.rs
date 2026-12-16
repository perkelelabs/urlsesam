use std::cell::{Cell, RefCell};
use std::process::Command;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use urlsesam_core::config::{Config, CustomTarget, Rule, Target, config_path, generate_id};
use urlsesam_core::discover::{
    DiscoveredTargets, TargetOption, describe_target, discover_all, resolve_target_options,
};
use urlsesam_core::history::{clear_history, load_history};
use urlsesam_core::router::{
    LaunchPlan, URLSESAM_DEPTH_ENV, current_depth, route_url, validate_regex,
};
use urlsesam_core::system::{default_browser_status, set_as_default, set_default_browser};

use crate::make_color_dot;

struct AppState {
    config: Config,
    discovered: DiscoveredTargets,
    target_options: Vec<TargetOption>,
}

pub struct MainWindowController {
    pub window: adw::ApplicationWindow,
    toast_overlay: adw::ToastOverlay,
    banner: adw::Banner,
    default_combo: adw::ComboRow,
    rules_group: adw::PreferencesGroup,
    rule_rows: RefCell<Vec<gtk::Widget>>,
    tester_entry: adw::EntryRow,
    tester_result: adw::ActionRow,
    recent_group: adw::PreferencesGroup,
    recent_rows: RefCell<Vec<gtk::Widget>>,
    default_status_row: adw::ActionRow,
    default_action_btn: gtk::Button,
    unwrap_switch: adw::SwitchRow,
    strip_switch: adw::SwitchRow,
    history_switch: adw::SwitchRow,
    custom_group: adw::PreferencesGroup,
    custom_rows: RefCell<Vec<gtk::Widget>>,
    discovered_group: adw::PreferencesGroup,
    discovered_rows: RefCell<Vec<gtk::Widget>>,
    syncing_ui: Cell<bool>,
    state: RefCell<AppState>,
}

impl MainWindowController {
    pub fn new(app: &adw::Application, initial_tab: Option<&str>) -> Rc<Self> {
        let discovered = discover_all();
        let config = Config::load_or_default(&discovered)
            .unwrap_or_else(|_| Config::default_for_discovered(&discovered));
        let target_options = resolve_target_options(&config, &discovered);

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("URLSesam")
            .default_width(780)
            .default_height(700)
            .build();

        let toast_overlay = adw::ToastOverlay::new();
        let toolbar = adw::ToolbarView::new();
        let header = adw::HeaderBar::builder()
            .centering_policy(adw::CenteringPolicy::Strict)
            .build();

        let stack = adw::ViewStack::new();
        let switcher = adw::ViewSwitcher::builder()
            .stack(&stack)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .build();
        header.set_title_widget(Some(&switcher));
        toolbar.add_top_bar(&header);

        let banner = adw::Banner::builder()
            .title("URLSesam is not set as your default web browser")
            .button_label("Set as Default")
            .build();

        // --- Tab 1: Rules ---
        let rules_page = adw::PreferencesPage::new();
        let default_group = adw::PreferencesGroup::builder()
            .title("Default Target")
            .description("Used when no routing rule matches")
            .build();
        let default_combo = adw::ComboRow::builder().title("Open links with").build();
        default_group.add(&default_combo);
        rules_page.add(&default_group);

        let add_rule_btn = gtk::Button::builder()
            .label("Add Rule")
            .icon_name("list-add-symbolic")
            .css_classes(["flat"])
            .build();
        let rules_group = adw::PreferencesGroup::builder()
            .title("Routing Rules")
            .description("Evaluated top to bottom; first matching rule wins")
            .header_suffix(&add_rule_btn)
            .build();
        rules_page.add(&rules_group);

        let tester_open_btn = gtk::Button::builder()
            .label("Open")
            .valign(gtk::Align::Center)
            .css_classes(["suggested-action"])
            .build();
        let tester_group = adw::PreferencesGroup::builder()
            .title("Live URL Tester")
            .description("Paste any URL to preview redirect unwrapping and rule matching")
            .build();
        let tester_entry = adw::EntryRow::builder()
            .title("Test URL")
            .text("https://github.com/perkelelabs/urlsesam")
            .build();
        tester_entry.add_suffix(&tester_open_btn);
        let tester_result = adw::ActionRow::builder()
            .title("Match preview")
            .subtitle("Type a URL above")
            .build();
        tester_group.add(&tester_entry);
        tester_group.add(&tester_result);
        rules_page.add(&tester_group);

        let rules_scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&rules_page)
            .build();
        let rules_vbox = gtk::Box::new(gtk::Orientation::Vertical, 0);
        rules_vbox.append(&banner);
        rules_vbox.append(&rules_scroll);
        stack.add_titled_with_icon(&rules_vbox, Some("rules"), "Rules", "view-list-symbolic");

        // --- Tab 2: Recent ---
        let recent_page = adw::PreferencesPage::new();
        let recent_header_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let refresh_recent_btn = gtk::Button::builder()
            .icon_name("view-refresh-symbolic")
            .tooltip_text("Refresh recent links")
            .css_classes(["flat"])
            .build();
        let clear_recent_btn = gtk::Button::builder()
            .label("Clear")
            .css_classes(["flat"])
            .build();
        recent_header_box.append(&refresh_recent_btn);
        recent_header_box.append(&clear_recent_btn);
        let recent_group = adw::PreferencesGroup::builder()
            .title("Recent Routed Links")
            .description("History of links routed through URLSesam")
            .header_suffix(&recent_header_box)
            .build();
        recent_page.add(&recent_group);
        let recent_scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&recent_page)
            .build();
        stack.add_titled_with_icon(
            &recent_scroll,
            Some("recent"),
            "Recent",
            "document-open-recent-symbolic",
        );

        // --- Tab 3: Settings ---
        let settings_page = adw::PreferencesPage::new();

        let sys_group = adw::PreferencesGroup::builder()
            .title("System Integration")
            .build();
        let default_action_btn = gtk::Button::builder()
            .label("Set as Default")
            .valign(gtk::Align::Center)
            .build();
        let default_status_row = adw::ActionRow::builder()
            .title("Default web browser")
            .build();
        default_status_row.add_suffix(&default_action_btn);
        sys_group.add(&default_status_row);

        let open_cfg_btn = gtk::Button::builder()
            .label("Open")
            .valign(gtk::Align::Center)
            .build();
        let cfg_row = adw::ActionRow::builder()
            .title("Configuration file")
            .subtitle(config_path().display().to_string())
            .build();
        cfg_row.add_suffix(&open_cfg_btn);
        sys_group.add(&cfg_row);
        settings_page.add(&sys_group);

        let proc_group = adw::PreferencesGroup::builder()
            .title("URL Processing")
            .build();
        let unwrap_switch = adw::SwitchRow::builder()
            .title("Unwrap redirect links")
            .subtitle("Extract target URL from Google, Slack, Facebook, and Outlook SafeLinks")
            .build();
        let strip_switch = adw::SwitchRow::builder()
            .title("Strip tracking parameters")
            .subtitle("Remove utm_*, fbclid, gclid, and similar query parameters")
            .build();
        let history_switch = adw::SwitchRow::builder()
            .title("Record recent links")
            .subtitle("Keep the last 100 routed URLs for quick rule creation")
            .build();
        proc_group.add(&unwrap_switch);
        proc_group.add(&strip_switch);
        proc_group.add(&history_switch);
        settings_page.add(&proc_group);

        let add_custom_btn = gtk::Button::builder()
            .label("Add Command")
            .icon_name("list-add-symbolic")
            .css_classes(["flat"])
            .build();
        let custom_group = adw::PreferencesGroup::builder()
            .title("Custom Commands")
            .description("Launch links with external tools such as mpv, curl, or scripts")
            .header_suffix(&add_custom_btn)
            .build();
        settings_page.add(&custom_group);

        let refresh_disc_btn = gtk::Button::builder()
            .icon_name("view-refresh-symbolic")
            .tooltip_text("Rescan profiles and browsers")
            .css_classes(["flat"])
            .build();
        let discovered_group = adw::PreferencesGroup::builder()
            .title("Discovered Browsers &amp; Profiles")
            .description("Auto-detected Firefox Profile Groups, Chromium profiles, and browsers")
            .header_suffix(&refresh_disc_btn)
            .build();
        settings_page.add(&discovered_group);

        let settings_scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&settings_page)
            .build();
        stack.add_titled_with_icon(
            &settings_scroll,
            Some("settings"),
            "Settings",
            "emblem-system-symbolic",
        );

        if let Some(tab) = initial_tab {
            match tab {
                "rules" | "recent" | "settings" => stack.set_visible_child_name(tab),
                _ => {}
            }
        }

        toolbar.set_content(Some(&stack));
        toast_overlay.set_child(Some(&toolbar));
        window.set_content(Some(&toast_overlay));

        let ctrl = Rc::new(Self {
            window,
            toast_overlay,
            banner,
            default_combo,
            rules_group,
            rule_rows: RefCell::new(Vec::new()),
            tester_entry,
            tester_result,
            recent_group,
            recent_rows: RefCell::new(Vec::new()),
            default_status_row,
            default_action_btn,
            unwrap_switch,
            strip_switch,
            history_switch,
            custom_group,
            custom_rows: RefCell::new(Vec::new()),
            discovered_group,
            discovered_rows: RefCell::new(Vec::new()),
            syncing_ui: Cell::new(false),
            state: RefCell::new(AppState {
                config,
                discovered,
                target_options,
            }),
        });

        ctrl.wire_signals(
            add_rule_btn,
            tester_open_btn,
            refresh_recent_btn,
            clear_recent_btn,
            open_cfg_btn,
            add_custom_btn,
            refresh_disc_btn,
        );
        ctrl.refresh_all();
        ctrl
    }

    #[allow(clippy::too_many_arguments)]
    fn wire_signals(
        self: &Rc<Self>,
        add_rule_btn: gtk::Button,
        tester_open_btn: gtk::Button,
        refresh_recent_btn: gtk::Button,
        clear_recent_btn: gtk::Button,
        open_cfg_btn: gtk::Button,
        add_custom_btn: gtk::Button,
        refresh_disc_btn: gtk::Button,
    ) {
        let c = self.clone();
        self.banner.connect_button_clicked(move |_| {
            c.handle_set_default();
        });

        let c = self.clone();
        self.default_action_btn.connect_clicked(move |_| {
            c.handle_toggle_default();
        });

        let c = self.clone();
        self.default_combo.connect_selected_notify(move |combo| {
            if c.syncing_ui.get() {
                return;
            }
            let idx = combo.selected() as usize;
            let res = {
                let mut st = c.state.borrow_mut();
                if let Some(opt) = st.target_options.get(idx).cloned() {
                    st.config.default_target = opt.target;
                    Some(st.config.save())
                } else {
                    None
                }
            };
            if let Some(save_res) = res {
                if let Err(e) = save_res {
                    c.show_toast(&format!("Failed to save config: {e}"));
                } else {
                    c.refresh_tester();
                }
            }
        });

        let c = self.clone();
        add_rule_btn.connect_clicked(move |_| {
            c.open_rule_dialog(None, None);
        });

        let c = self.clone();
        self.tester_entry.connect_changed(move |_| {
            c.refresh_tester();
        });

        let c = self.clone();
        tester_open_btn.connect_clicked(move |_| {
            c.launch_tester_url();
        });

        let c = self.clone();
        refresh_recent_btn.connect_clicked(move |_| {
            c.refresh_recent();
        });

        let c = self.clone();
        clear_recent_btn.connect_clicked(move |_| {
            if let Err(e) = clear_history() {
                c.show_toast(&format!("Failed to clear history: {e}"));
            } else {
                c.refresh_recent();
                c.show_toast("History cleared");
            }
        });

        let c = self.clone();
        open_cfg_btn.connect_clicked(move |_| {
            let path = config_path();
            if !path.exists() {
                let _ = c.state.borrow().config.save();
            }
            if let Err(e) = Command::new("xdg-open").arg(&path).spawn() {
                c.show_toast(&format!("Failed to open config: {e}"));
            }
        });

        let c = self.clone();
        self.unwrap_switch.connect_active_notify(move |sw| {
            if c.syncing_ui.get() {
                return;
            }
            let res = {
                let mut st = c.state.borrow_mut();
                st.config.url_processing.unwrap_redirects = sw.is_active();
                st.config.save()
            };
            if let Err(e) = res {
                c.show_toast(&format!("Failed to save: {e}"));
            } else {
                c.refresh_tester();
            }
        });

        let c = self.clone();
        self.strip_switch.connect_active_notify(move |sw| {
            if c.syncing_ui.get() {
                return;
            }
            let res = {
                let mut st = c.state.borrow_mut();
                st.config.url_processing.strip_tracking = sw.is_active();
                st.config.save()
            };
            if let Err(e) = res {
                c.show_toast(&format!("Failed to save: {e}"));
            } else {
                c.refresh_tester();
            }
        });

        let c = self.clone();
        self.history_switch.connect_active_notify(move |sw| {
            if c.syncing_ui.get() {
                return;
            }
            let res = {
                let mut st = c.state.borrow_mut();
                st.config.url_processing.record_history = sw.is_active();
                st.config.save()
            };
            if let Err(e) = res {
                c.show_toast(&format!("Failed to save: {e}"));
            }
        });

        let c = self.clone();
        add_custom_btn.connect_clicked(move |_| {
            c.open_custom_command_dialog();
        });

        let c = self.clone();
        refresh_disc_btn.connect_clicked(move |_| {
            {
                let mut st = c.state.borrow_mut();
                st.discovered = discover_all();
                st.target_options = resolve_target_options(&st.config, &st.discovered);
            }
            c.refresh_all();
            c.show_toast("Rescanned browsers and profiles");
        });
    }

    fn show_toast(&self, msg: &str) {
        self.toast_overlay.add_toast(adw::Toast::new(msg));
    }

    fn handle_set_default(&self) {
        match set_as_default() {
            Ok(()) => {
                self.refresh_default_browser_status();
                self.show_toast("URLSesam is now your default web browser");
            }
            Err(e) => {
                self.show_toast(&format!("Could not set default browser: {e}"));
            }
        }
    }

    fn handle_toggle_default(&self) {
        let status = default_browser_status();
        if status.is_urlsesam {
            let fallback = {
                let st = self.state.borrow();
                st.discovered
                    .browsers
                    .iter()
                    .find(|b| b.desktop_id == "org.mozilla.firefox.desktop")
                    .or_else(|| st.discovered.browsers.first())
                    .map(|b| b.desktop_id.clone())
                    .unwrap_or_else(|| "org.mozilla.firefox.desktop".to_string())
            };
            match set_default_browser(&fallback) {
                Ok(()) => {
                    self.refresh_default_browser_status();
                    self.show_toast(&format!("Restored default browser to {fallback}"));
                }
                Err(e) => self.show_toast(&format!("Failed to restore default browser: {e}")),
            }
        } else {
            self.handle_set_default();
        }
    }

    fn refresh_all(self: &Rc<Self>) {
        self.refresh_default_browser_status();
        self.refresh_default_target_combo();
        self.refresh_switches();
        self.refresh_rules();
        self.refresh_tester();
        self.refresh_recent();
        self.refresh_custom_commands();
        self.refresh_discovered();
    }

    fn refresh_default_browser_status(&self) {
        let status = default_browser_status();
        self.banner.set_revealed(!status.is_urlsesam);

        if status.is_urlsesam {
            self.default_status_row
                .set_subtitle("Active: URLSesam (io.github.perkelelabs.UrlSesam.desktop)");
            self.default_action_btn.set_label("Restore Browser");
            self.default_action_btn.remove_css_class("suggested-action");
        } else {
            let cur = status.current.as_deref().unwrap_or("none");
            self.default_status_row
                .set_subtitle(&format!("Current: {cur}"));
            self.default_action_btn.set_label("Set as Default");
            self.default_action_btn.add_css_class("suggested-action");
        }
    }

    fn refresh_default_target_combo(&self) {
        self.syncing_ui.set(true);
        let (labels_owned, selected_idx) = {
            let mut st = self.state.borrow_mut();
            st.target_options = resolve_target_options(&st.config, &st.discovered);
            let labels: Vec<String> = st.target_options.iter().map(|o| o.label.clone()).collect();
            let idx = st
                .target_options
                .iter()
                .position(|o| o.target == st.config.default_target)
                .unwrap_or(0);
            (labels, idx)
        };
        let label_refs: Vec<&str> = labels_owned.iter().map(String::as_str).collect();
        let model = gtk::StringList::new(&label_refs);
        self.default_combo.set_model(Some(&model));
        self.default_combo.set_selected(selected_idx as u32);
        self.syncing_ui.set(false);
    }

    fn refresh_switches(&self) {
        self.syncing_ui.set(true);
        let (unwrap_redirects, strip_tracking, record_history) = {
            let st = self.state.borrow();
            (
                st.config.url_processing.unwrap_redirects,
                st.config.url_processing.strip_tracking,
                st.config.url_processing.record_history,
            )
        };
        self.unwrap_switch.set_active(unwrap_redirects);
        self.strip_switch.set_active(strip_tracking);
        self.history_switch.set_active(record_history);
        self.syncing_ui.set(false);
    }

    fn clear_group_rows(group: &adw::PreferencesGroup, store: &RefCell<Vec<gtk::Widget>>) {
        for w in store.borrow_mut().drain(..) {
            group.remove(&w);
        }
    }

    fn refresh_rules(self: &Rc<Self>) {
        Self::clear_group_rows(&self.rules_group, &self.rule_rows);
        let st = self.state.borrow();
        if st.config.rules.is_empty() {
            let empty = adw::ActionRow::builder()
                .title("No routing rules yet")
                .subtitle("Click Add Rule to route specific domains or paths to a profile")
                .build();
            self.rules_group.add(&empty);
            self.rule_rows.borrow_mut().push(empty.upcast());
            return;
        }

        let rule_count = st.config.rules.len();
        let rules_snapshot = st.config.rules.clone();
        let cfg_snapshot = st.config.clone();
        let disc_snapshot = st.discovered.clone();
        drop(st);

        for (idx, rule) in rules_snapshot.iter().enumerate() {
            let target_desc = describe_target(&rule.target, &cfg_snapshot, &disc_snapshot);
            let criteria = summarize_rule_criteria(rule);
            let sub = format!("{criteria} -> {}", target_desc.label);

            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&rule.name))
                .subtitle(glib::markup_escape_text(&sub))
                .build();
            row.add_prefix(&make_color_dot(target_desc.color.as_deref()));

            let enabled_sw = gtk::Switch::builder()
                .active(rule.enabled)
                .valign(gtk::Align::Center)
                .build();
            let c_toggle = self.clone();
            enabled_sw.connect_state_set(move |_, active| {
                let mut st = c_toggle.state.borrow_mut();
                if let Some(r) = st.config.rules.get_mut(idx) {
                    r.enabled = active;
                    let _ = st.config.save();
                }
                drop(st);
                c_toggle.refresh_tester();
                glib::Propagation::Proceed
            });
            row.add_suffix(&enabled_sw);

            let up_btn = gtk::Button::builder()
                .icon_name("go-up-symbolic")
                .valign(gtk::Align::Center)
                .sensitive(idx > 0)
                .tooltip_text("Move up")
                .css_classes(["flat"])
                .build();
            let c_up = self.clone();
            up_btn.connect_clicked(move |_| {
                {
                    let mut st = c_up.state.borrow_mut();
                    if idx > 0 && idx < st.config.rules.len() {
                        st.config.rules.swap(idx - 1, idx);
                        let _ = st.config.save();
                    }
                }
                c_up.refresh_rules();
                c_up.refresh_tester();
            });
            row.add_suffix(&up_btn);

            let down_btn = gtk::Button::builder()
                .icon_name("go-down-symbolic")
                .valign(gtk::Align::Center)
                .sensitive(idx + 1 < rule_count)
                .tooltip_text("Move down")
                .css_classes(["flat"])
                .build();
            let c_down = self.clone();
            down_btn.connect_clicked(move |_| {
                {
                    let mut st = c_down.state.borrow_mut();
                    if idx + 1 < st.config.rules.len() {
                        st.config.rules.swap(idx, idx + 1);
                        let _ = st.config.save();
                    }
                }
                c_down.refresh_rules();
                c_down.refresh_tester();
            });
            row.add_suffix(&down_btn);

            let edit_btn = gtk::Button::builder()
                .icon_name("document-edit-symbolic")
                .valign(gtk::Align::Center)
                .tooltip_text("Edit rule")
                .css_classes(["flat"])
                .build();
            let c_edit = self.clone();
            edit_btn.connect_clicked(move |_| {
                c_edit.open_rule_dialog(Some(idx), None);
            });
            row.add_suffix(&edit_btn);

            let del_btn = gtk::Button::builder()
                .icon_name("user-trash-symbolic")
                .valign(gtk::Align::Center)
                .tooltip_text("Delete rule")
                .css_classes(["flat"])
                .build();
            let c_del = self.clone();
            del_btn.connect_clicked(move |_| {
                {
                    let mut st = c_del.state.borrow_mut();
                    if idx < st.config.rules.len() {
                        st.config.rules.remove(idx);
                        let _ = st.config.save();
                    }
                }
                c_del.refresh_rules();
                c_del.refresh_tester();
            });
            row.add_suffix(&del_btn);

            self.rules_group.add(&row);
            self.rule_rows.borrow_mut().push(row.upcast());
        }
    }

    fn refresh_tester(&self) {
        let raw = self.tester_entry.text().to_string();
        if raw.trim().is_empty() {
            self.tester_result.set_title("Enter a URL above");
            self.tester_result.set_subtitle("");
            return;
        }
        let st = self.state.borrow();
        let d = route_url(&raw, &st.config, &st.discovered);
        let rule_label = d.matched_rule_name.as_deref().unwrap_or("Default target");
        let title = format!("{rule_label} -> {}", d.target_label);
        let cmd_text = match &d.plan {
            LaunchPlan::DirectCommand { program, args } => {
                format!("{program} {}", args.join(" "))
            }
            LaunchPlan::OpenPicker { url } => format!("urlsesam-app --pick {url}"),
        };
        self.tester_result
            .set_title(&glib::markup_escape_text(&title));
        self.tester_result
            .set_subtitle(&glib::markup_escape_text(&cmd_text));
    }

    fn launch_tester_url(&self) {
        let raw = self.tester_entry.text().to_string();
        if raw.trim().is_empty() {
            return;
        }
        let st = self.state.borrow();
        let d = route_url(&raw, &st.config, &st.discovered);
        match d.plan {
            LaunchPlan::DirectCommand { program, args } => {
                let next_depth = current_depth().saturating_add(1);
                if let Err(e) = Command::new(&program)
                    .args(&args)
                    .env(URLSESAM_DEPTH_ENV, next_depth.to_string())
                    .spawn()
                {
                    self.show_toast(&format!("Launch failed: {e}"));
                }
            }
            LaunchPlan::OpenPicker { url } => {
                if let Ok(exe) = std::env::current_exe()
                    && let Err(e) = Command::new(exe).args(["--pick", &url]).spawn()
                {
                    self.show_toast(&format!("Picker failed: {e}"));
                }
            }
        }
    }

    fn refresh_recent(self: &Rc<Self>) {
        Self::clear_group_rows(&self.recent_group, &self.recent_rows);
        let entries = load_history();
        if entries.is_empty() {
            let empty = adw::ActionRow::builder()
                .title("No routed links recorded yet")
                .subtitle("Links opened through URLSesam appear here")
                .build();
            self.recent_group.add(&empty);
            self.recent_rows.borrow_mut().push(empty.upcast());
            return;
        }

        for entry in entries.into_iter().take(40) {
            let title = if entry.host.is_empty() {
                entry.final_url.clone()
            } else {
                entry.host.clone()
            };
            let rule_part = entry.matched_rule.as_deref().unwrap_or("Default");
            let sub = format!(
                "{} | {rule_part} -> {}",
                entry.final_url, entry.target_label
            );

            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&title))
                .subtitle(glib::markup_escape_text(&sub))
                .build();

            let add_btn = gtk::Button::builder()
                .label("+ Rule")
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build();
            let c_add = self.clone();
            let host_clone = entry.host.clone();
            add_btn.connect_clicked(move |_| {
                c_add.open_rule_dialog(None, Some(host_clone.clone()));
            });
            add_btn.set_sensitive(!entry.host.is_empty());
            row.add_suffix(&add_btn);

            let pick_btn = gtk::Button::builder()
                .label("Pick")
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build();
            let url_clone = entry.final_url.clone();
            let c_pick = self.clone();
            pick_btn.connect_clicked(move |_| {
                if let Ok(exe) = std::env::current_exe()
                    && let Err(e) = Command::new(exe).args(["--pick", &url_clone]).spawn()
                {
                    c_pick.show_toast(&format!("Failed to open picker: {e}"));
                }
            });
            row.add_suffix(&pick_btn);

            self.recent_group.add(&row);
            self.recent_rows.borrow_mut().push(row.upcast());
        }
    }

    fn refresh_custom_commands(self: &Rc<Self>) {
        Self::clear_group_rows(&self.custom_group, &self.custom_rows);
        let customs = self.state.borrow().config.custom_targets.clone();
        if customs.is_empty() {
            let empty = adw::ActionRow::builder()
                .title("No custom commands configured")
                .subtitle("Add commands to route matching URLs to any local executable")
                .build();
            self.custom_group.add(&empty);
            self.custom_rows.borrow_mut().push(empty.upcast());
            return;
        }

        for ct in customs {
            let sub = format!("{} {}", ct.program, ct.args.join(" "));
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&ct.label))
                .subtitle(glib::markup_escape_text(sub.trim()))
                .build();
            let del_btn = gtk::Button::builder()
                .icon_name("user-trash-symbolic")
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build();
            let id_to_del = ct.id.clone();
            let c = self.clone();
            del_btn.connect_clicked(move |_| {
                {
                    let mut st = c.state.borrow_mut();
                    st.config.custom_targets.retain(|x| x.id != id_to_del);
                    let _ = st.config.save();
                }
                c.refresh_default_target_combo();
                c.refresh_custom_commands();
                c.refresh_rules();
            });
            row.add_suffix(&del_btn);
            self.custom_group.add(&row);
            self.custom_rows.borrow_mut().push(row.upcast());
        }
    }

    fn refresh_discovered(&self) {
        Self::clear_group_rows(&self.discovered_group, &self.discovered_rows);
        let disc = self.state.borrow().discovered.clone();

        for ff in &disc.firefox_profiles {
            let sub = format!(
                "{} | {}{}",
                ff.installation_label,
                ff.dir_name,
                if ff.is_default { " (default)" } else { "" }
            );
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&format!("Firefox: {}", ff.name)))
                .subtitle(glib::markup_escape_text(&sub))
                .build();
            row.add_prefix(&make_color_dot(ff.theme_bg.as_deref()));
            self.discovered_group.add(&row);
            self.discovered_rows.borrow_mut().push(row.upcast());
        }

        for ch in &disc.chromium_profiles {
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&format!(
                    "{}: {}",
                    ch.browser_label, ch.display_name
                )))
                .subtitle(glib::markup_escape_text(&ch.profile_dir))
                .build();
            self.discovered_group.add(&row);
            self.discovered_rows.borrow_mut().push(row.upcast());
        }

        for br in &disc.browsers {
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&br.name))
                .subtitle(glib::markup_escape_text(&br.desktop_id))
                .build();
            self.discovered_group.add(&row);
            self.discovered_rows.borrow_mut().push(row.upcast());
        }
    }

    fn open_rule_dialog(self: &Rc<Self>, edit_index: Option<usize>, prefill_host: Option<String>) {
        let st = self.state.borrow();
        let existing = edit_index.and_then(|i| st.config.rules.get(i).cloned());
        let options = st.target_options.clone();
        drop(st);

        let dlg = adw::Window::builder()
            .transient_for(&self.window)
            .modal(true)
            .title(if existing.is_some() {
                "Edit Rule"
            } else {
                "New Routing Rule"
            })
            .default_width(480)
            .default_height(560)
            .build();

        let tv = adw::ToolbarView::new();
        let hb = adw::HeaderBar::new();
        let cancel_btn = gtk::Button::with_label("Cancel");
        let save_btn = gtk::Button::builder()
            .label("Save")
            .css_classes(["suggested-action"])
            .build();
        hb.pack_start(&cancel_btn);
        hb.pack_end(&save_btn);
        tv.add_top_bar(&hb);

        let page = adw::PreferencesPage::new();
        let name_grp = adw::PreferencesGroup::new();
        let if_grp = adw::PreferencesGroup::builder()
            .title("If URL matches")
            .build();
        let then_grp = adw::PreferencesGroup::builder()
            .title("Then open with")
            .build();

        let name_row = adw::EntryRow::builder().title("Rule name").build();
        let target_labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
        let target_model = gtk::StringList::new(&target_labels);
        let target_row = adw::ComboRow::builder()
            .title("Target")
            .model(&target_model)
            .build();

        let hosts_row = adw::EntryRow::builder()
            .title("Hosts (comma-separated, e.g. github.com, *.acme.com)")
            .build();
        let paths_row = adw::EntryRow::builder()
            .title("Path prefixes or globs (e.g. /acme-, /admin/*)")
            .build();
        let query_row = adw::EntryRow::builder()
            .title("Query contains (comma-separated)")
            .build();
        let regex_row = adw::EntryRow::builder()
            .title("URL regex (optional)")
            .build();

        if let Some(ref r) = existing {
            name_row.set_text(&r.name);
            hosts_row.set_text(&r.hosts.join(", "));
            paths_row.set_text(&r.path_prefixes.join(", "));
            query_row.set_text(&r.query_contains.join(", "));
            regex_row.set_text(&r.url_regex);
            if let Some(pos) = options.iter().position(|o| o.target == r.target) {
                target_row.set_selected(pos as u32);
            }
        } else if let Some(ref h) = prefill_host {
            name_row.set_text(h);
            hosts_row.set_text(h);
        }

        name_grp.add(&name_row);
        if_grp.add(&hosts_row);
        if_grp.add(&paths_row);
        if_grp.add(&query_row);
        if_grp.add(&regex_row);
        then_grp.add(&target_row);
        page.add(&name_grp);
        page.add(&if_grp);
        page.add(&then_grp);

        let err_lbl = gtk::Label::builder()
            .xalign(0.0)
            .margin_start(16)
            .margin_end(16)
            .margin_bottom(8)
            .css_classes(["urlsesam-error-text"])
            .visible(false)
            .build();

        let vbox = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&page)
            .build();
        vbox.append(&scroll);
        vbox.append(&err_lbl);
        tv.set_content(Some(&vbox));
        dlg.set_content(Some(&tv));

        let d_cancel = dlg.clone();
        cancel_btn.connect_clicked(move |_| d_cancel.close());

        let c = self.clone();
        let d_save = dlg.clone();
        save_btn.connect_clicked(move |_| {
            let hosts = split_csv(&hosts_row.text());
            let path_prefixes = split_csv(&paths_row.text());
            let query_contains = split_csv(&query_row.text());
            let url_regex = regex_row.text().trim().to_string();

            if hosts.is_empty()
                && path_prefixes.is_empty()
                && query_contains.is_empty()
                && url_regex.is_empty()
            {
                err_lbl.set_text("Specify at least one host, path, query, or regex condition.");
                err_lbl.set_visible(true);
                return;
            }
            if let Err(e) = validate_regex(&url_regex) {
                err_lbl.set_text(&format!("Invalid regular expression: {e}"));
                err_lbl.set_visible(true);
                return;
            }

            let target = options
                .get(target_row.selected() as usize)
                .map(|o| o.target.clone())
                .unwrap_or(Target::Picker);

            let mut name = name_row.text().trim().to_string();
            if name.is_empty() {
                name = hosts
                    .first()
                    .cloned()
                    .or_else(|| path_prefixes.first().cloned())
                    .unwrap_or_else(|| "Custom Rule".to_string());
            }

            let rule = Rule {
                id: existing
                    .as_ref()
                    .map(|r| r.id.clone())
                    .unwrap_or_else(|| generate_id("rule")),
                name,
                enabled: existing.as_ref().map(|r| r.enabled).unwrap_or(true),
                hosts,
                path_prefixes,
                query_contains,
                url_regex,
                target,
            };

            {
                let mut st = c.state.borrow_mut();
                if let Some(idx) = edit_index {
                    if idx < st.config.rules.len() {
                        st.config.rules[idx] = rule;
                    }
                } else {
                    st.config.rules.push(rule);
                }
                if let Err(e) = st.config.save() {
                    err_lbl.set_text(&format!("Failed to save config: {e}"));
                    err_lbl.set_visible(true);
                    return;
                }
            }
            c.refresh_rules();
            c.refresh_tester();
            d_save.close();
        });

        dlg.present();
    }

    fn open_custom_command_dialog(self: &Rc<Self>) {
        let dlg = adw::Window::builder()
            .transient_for(&self.window)
            .modal(true)
            .title("Add Custom Command")
            .default_width(440)
            .default_height(320)
            .build();

        let tv = adw::ToolbarView::new();
        let hb = adw::HeaderBar::new();
        let cancel_btn = gtk::Button::with_label("Cancel");
        let save_btn = gtk::Button::builder()
            .label("Add")
            .css_classes(["suggested-action"])
            .build();
        hb.pack_start(&cancel_btn);
        hb.pack_end(&save_btn);
        tv.add_top_bar(&hb);

        let page = adw::PreferencesPage::new();
        let grp = adw::PreferencesGroup::new();
        let label_row = adw::EntryRow::builder()
            .title("Display label (e.g. Open in MPV)")
            .build();
        let prog_row = adw::EntryRow::builder()
            .title("Executable (e.g. mpv)")
            .build();
        let args_row = adw::EntryRow::builder()
            .title("Arguments (space-separated, use {url})")
            .text("{url}")
            .build();
        grp.add(&label_row);
        grp.add(&prog_row);
        grp.add(&args_row);
        page.add(&grp);
        tv.set_content(Some(&page));
        dlg.set_content(Some(&tv));

        let d_cancel = dlg.clone();
        cancel_btn.connect_clicked(move |_| d_cancel.close());

        let c = self.clone();
        let d_save = dlg.clone();
        save_btn.connect_clicked(move |_| {
            let label = label_row.text().trim().to_string();
            let program = prog_row.text().trim().to_string();
            if label.is_empty() || program.is_empty() {
                return;
            }
            let args: Vec<String> = args_row
                .text()
                .split_whitespace()
                .map(str::to_string)
                .collect();
            let ct = CustomTarget {
                id: generate_id("cmd"),
                label,
                program,
                args,
            };
            {
                let mut st = c.state.borrow_mut();
                st.config.custom_targets.push(ct);
                let _ = st.config.save();
            }
            c.refresh_default_target_combo();
            c.refresh_custom_commands();
            d_save.close();
        });

        dlg.present();
    }
}

fn split_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn summarize_rule_criteria(rule: &Rule) -> String {
    let mut parts = Vec::new();
    if !rule.hosts.is_empty() {
        parts.push(rule.hosts.join(", "));
    }
    if !rule.path_prefixes.is_empty() {
        parts.push(format!("path {}", rule.path_prefixes.join(", ")));
    }
    if !rule.query_contains.is_empty() {
        parts.push(format!("query {}", rule.query_contains.join(", ")));
    }
    if !rule.url_regex.trim().is_empty() {
        parts.push(format!("regex /{}/", rule.url_regex.trim()));
    }
    if parts.is_empty() {
        "Always".to_string()
    } else {
        parts.join(" & ")
    }
}
