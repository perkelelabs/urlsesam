use std::cell::RefCell;
use std::process::Command;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gdk;
use gtk::gio;
use gtk::glib;

use urlsesam_core::activation::{
    DESKTOP_STARTUP_ID_ENV, XDG_ACTIVATION_TOKEN_ENV, mint_missing_activation_token,
};
use urlsesam_core::config::{Config, Rule, Target, generate_id};
use urlsesam_core::discover::{TargetOption, discover_all, resolve_target_options};
use urlsesam_core::router::{
    LaunchPlan, URLSESAM_DEPTH_ENV, build_decision, current_depth, extract_host,
};
use urlsesam_core::url_clean::clean_url;

use crate::make_color_dot;

pub fn build_picker_window(app: &adw::Application, raw_url: &str) -> adw::ApplicationWindow {
    let discovered = discover_all();
    let config = Config::load_or_default(&discovered)
        .unwrap_or_else(|_| Config::default_for_discovered(&discovered));
    let final_url = clean_url(raw_url, &config.url_processing);
    let host = extract_host(&final_url);

    let options: Vec<TargetOption> = resolve_target_options(&config, &discovered)
        .into_iter()
        .filter(|opt| !matches!(opt.target, Target::Picker))
        .collect();

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Open Link With")
        .default_width(460)
        .default_height(520)
        .resizable(false)
        .build();

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::builder()
        .centering_policy(adw::CenteringPolicy::Strict)
        .build();
    let cancel_btn = gtk::Button::with_label("Cancel");
    header.pack_start(&cancel_btn);
    toolbar.add_top_bar(&header);

    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(14)
        .margin_start(14)
        .margin_end(14)
        .build();

    let url_card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .css_classes(["urlsesam-url-card"])
        .build();

    let host_text = if host.is_empty() {
        "Local or Custom URL".to_string()
    } else {
        host.clone()
    };
    let host_lbl = gtk::Label::builder()
        .label(&host_text)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["urlsesam-url-host"])
        .build();
    let full_lbl = gtk::Label::builder()
        .label(&final_url)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .css_classes(["urlsesam-url-full"])
        .build();
    url_card.append(&host_lbl);
    url_card.append(&full_lbl);
    body.append(&url_card);

    let remember_check =
        gtk::CheckButton::with_label(&format!("Always open {host} with this choice"));
    remember_check.set_visible(!host.is_empty());
    body.append(&remember_check);

    let list_box = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .activate_on_single_click(true)
        .css_classes(["urlsesam-picker-list"])
        .build();

    for (idx, opt) in options.iter().enumerate() {
        let row_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(10)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(8)
            .margin_end(8)
            .build();

        let dot = make_color_dot(opt.color.as_deref());
        row_box.append(&dot);

        let text_col = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(1)
            .hexpand(true)
            .build();
        let title_lbl = gtk::Label::builder()
            .label(&opt.label)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        title_lbl.add_css_class("heading");
        text_col.append(&title_lbl);

        if !opt.subtitle.is_empty() {
            let sub_lbl = gtk::Label::builder()
                .label(&opt.subtitle)
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["dim-label", "caption"])
                .build();
            text_col.append(&sub_lbl);
        }
        row_box.append(&text_col);

        if idx < 9 {
            let keycap = gtk::Label::builder()
                .label((idx + 1).to_string())
                .valign(gtk::Align::Center)
                .css_classes(["urlsesam-keycap"])
                .build();
            row_box.append(&keycap);
        }

        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&row_box));
        list_box.append(&row);
    }

    if let Some(first) = list_box.row_at_index(0) {
        list_box.select_row(Some(&first));
    }

    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .vexpand(true)
        .min_content_height(260)
        .child(&list_box)
        .build();
    body.append(&scroll);

    let footer = gtk::Label::builder()
        .label("Press 1-9 or Enter to open, Esc to cancel")
        .xalign(0.0)
        .css_classes(["dim-label", "caption"])
        .build();
    body.append(&footer);

    toolbar.set_content(Some(&body));
    window.set_content(Some(&toolbar));

    let state = Rc::new(RefCell::new((config, discovered, options)));
    let display = gtk::prelude::WidgetExt::display(&window);
    let app_c = app.clone();
    cancel_btn.connect_clicked(move |_| {
        app_c.quit();
    });

    let launch_index = {
        let state = state.clone();
        let app = app.clone();
        let remember = remember_check.clone();
        let display = display.clone();
        let raw_url = raw_url.to_string();
        let final_url = final_url.clone();
        let host = host.clone();
        Rc::new(move |idx: usize| {
            let (mut cfg, disc, opts) = {
                let b = state.borrow();
                (b.0.clone(), b.1.clone(), b.2.clone())
            };
            let Some(opt) = opts.get(idx) else {
                return;
            };
            if remember.is_active() && !host.is_empty() {
                cfg.rules.insert(
                    0,
                    Rule {
                        id: generate_id("rule"),
                        name: format!("Always {host}"),
                        enabled: true,
                        hosts: vec![host.clone()],
                        path_prefixes: Vec::new(),
                        query_contains: Vec::new(),
                        url_regex: String::new(),
                        target: opt.target.clone(),
                    },
                );
                if let Err(e) = cfg.save() {
                    eprintln!("urlsesam-app: failed to save rule: {e}");
                }
            }

            let decision = build_decision(
                raw_url.clone(),
                final_url.clone(),
                host.clone(),
                None,
                None,
                opt.target.clone(),
                &cfg,
                &disc,
            );
            if let LaunchPlan::DirectCommand { program, args } = decision.plan {
                let next_depth = current_depth().saturating_add(1);
                let mut cmd = Command::new(&program);
                cmd.args(&args)
                    .env(URLSESAM_DEPTH_ENV, next_depth.to_string());
                if let Some(token) = picker_activation_token(&display) {
                    cmd.env(XDG_ACTIVATION_TOKEN_ENV, &token)
                        .env(DESKTOP_STARTUP_ID_ENV, &token);
                }
                if let Err(e) = cmd.spawn() {
                    eprintln!("urlsesam-app: failed to launch {program}: {e}");
                }
            }
            app.quit();
        })
    };

    let launch_row = launch_index.clone();
    list_box.connect_row_activated(move |_, row| {
        let idx = row.index();
        if idx >= 0 {
            launch_row(idx as usize);
        }
    });

    let key_ctrl = gtk::EventControllerKey::new();
    let app_k = app.clone();
    let lb_k = list_box.clone();
    let launch_k = launch_index.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            app_k.quit();
            return glib::Propagation::Stop;
        }
        if key == gdk::Key::Return || key == gdk::Key::KP_Enter {
            if let Some(row) = lb_k.selected_row()
                && row.index() >= 0
            {
                launch_k(row.index() as usize);
            }
            return glib::Propagation::Stop;
        }
        if let Some(ch) = key.to_unicode()
            && let Some(digit) = ch.to_digit(10)
            && (1..=9).contains(&digit)
        {
            launch_k((digit - 1) as usize);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(key_ctrl);

    window
}

fn picker_activation_token(display: &gdk::Display) -> Option<String> {
    let ctx = display.app_launch_context();
    let gdk_token = ctx
        .startup_notify_id(gio::AppInfo::NONE, &[])
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty());
    gdk_token.or_else(mint_missing_activation_token)
}
