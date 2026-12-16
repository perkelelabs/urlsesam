mod picker;
mod window;

use std::path::PathBuf;
use std::time::Duration;

use adw::prelude::*;
use gtk::gdk;
use gtk::gio;
use gtk::glib;
use gtk::graphene;
use gtk::gsk;

use urlsesam_core::system::APP_ID;

#[derive(Debug, Clone, Default)]
struct AppArgs {
    pick_url: Option<String>,
    initial_tab: Option<String>,
    screenshot_out: Option<PathBuf>,
}

fn parse_args() -> AppArgs {
    let raw: Vec<String> = std::env::args().collect();
    let mut parsed = AppArgs::default();
    let mut i = 1;
    while i < raw.len() {
        match raw[i].as_str() {
            "--pick" => {
                if let Some(u) = raw.get(i + 1) {
                    parsed.pick_url = Some(u.clone());
                    i += 1;
                }
            }
            "--tab" => {
                if let Some(t) = raw.get(i + 1) {
                    parsed.initial_tab = Some(t.clone());
                    i += 1;
                }
            }
            "--screenshot" => {
                if let Some(p) = raw.get(i + 1) {
                    parsed.screenshot_out = Some(PathBuf::from(p));
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    parsed
}

pub fn load_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("style.css"));
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

pub fn make_color_dot(color: Option<&str>) -> gtk::Widget {
    if let Some((r, g, b)) = color.and_then(parse_css_rgb) {
        let area = gtk::DrawingArea::builder()
            .content_width(14)
            .content_height(14)
            .valign(gtk::Align::Center)
            .halign(gtk::Align::Center)
            .build();
        area.set_draw_func(move |_, cr, w, h| {
            let cx = w as f64 / 2.0;
            let cy = h as f64 / 2.0;
            let radius = (w.min(h) as f64 / 2.0) - 1.5;
            cr.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
            cr.set_source_rgb(r, g, b);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.28);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        });
        area.upcast()
    } else {
        gtk::Box::builder()
            .valign(gtk::Align::Center)
            .halign(gtk::Align::Center)
            .css_classes(["urlsesam-dot", "urlsesam-dot-default"])
            .build()
            .upcast()
    }
}

fn parse_css_rgb(s: &str) -> Option<(f64, f64, f64)> {
    let t = s.trim();
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()? as f64 / 255.0;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()? as f64 / 255.0;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()? as f64 / 255.0;
            return Some((r, g, b));
        }
        return None;
    }
    let inner = t
        .strip_prefix("rgb(")
        .or_else(|| t.strip_prefix("rgba("))?
        .strip_suffix(')')?;
    let mut parts = inner.split(',').map(|p| p.trim().parse::<f64>().ok());
    let r = parts.next()?? / 255.0;
    let g = parts.next()?? / 255.0;
    let b = parts.next()?? / 255.0;
    Some((r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)))
}

pub fn capture_screenshot_and_quit(
    win: adw::ApplicationWindow,
    app: adw::Application,
    out_path: PathBuf,
) {
    glib::timeout_add_local_once(Duration::from_millis(350), move || {
        let paintable = gtk::WidgetPaintable::new(Some(&win));
        let width = win.width().max(1) as f32;
        let height = win.height().max(1) as f32;
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, width as f64, height as f64);
        if let Some(node) = snapshot.to_node() {
            let rect = graphene::Rect::new(0.0, 0.0, width, height);
            if let Some(renderer) = win.renderer() {
                let texture = renderer.render_texture(node, Some(&rect));
                if let Err(e) = texture.save_to_png(&out_path) {
                    eprintln!("Failed to save screenshot: {e}");
                }
            } else {
                let renderer = gsk::CairoRenderer::new();
                if renderer
                    .realize_for_display(&gtk::prelude::WidgetExt::display(&win))
                    .is_ok()
                {
                    let texture = renderer.render_texture(node, Some(&rect));
                    if let Err(e) = texture.save_to_png(&out_path) {
                        eprintln!("Failed to save screenshot: {e}");
                    }
                    renderer.unrealize();
                }
            }
        }
        app.quit();
    });
}

fn main() -> glib::ExitCode {
    let args = parse_args();
    let flags = if args.pick_url.is_some() || args.screenshot_out.is_some() {
        gio::ApplicationFlags::NON_UNIQUE
    } else {
        gio::ApplicationFlags::empty()
    };

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(flags)
        .build();

    let args_clone = args.clone();
    app.connect_activate(move |app| {
        load_css();
        if let Some(ref pick_url) = args_clone.pick_url {
            let win = picker::build_picker_window(app, pick_url);
            win.present();
            if let Some(ref shot) = args_clone.screenshot_out {
                capture_screenshot_and_quit(win, app.clone(), shot.clone());
            }
        } else {
            if let Some(existing) = app.active_window() {
                existing.present();
                return;
            }
            let win = window::MainWindowController::new(app, args_clone.initial_tab.as_deref());
            win.window.present();
            if let Some(ref shot) = args_clone.screenshot_out {
                capture_screenshot_and_quit(win.window.clone(), app.clone(), shot.clone());
            }
        }
    });

    app.run_with_args(&Vec::<String>::new())
}
