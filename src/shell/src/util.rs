use gtk::prelude::*;
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

const CSS: &str = r#"
window.orl { background: #0b1222; }
.side { background: #080d18; border-right: 1px solid #1a263d; }
.side row { padding: 9px 14px; border-radius: 9px; margin: 1px 8px; color: #a7b6cc; }
.side row:hover { background: #111a2c; }
.side row:selected { background: #162238; color: #eaf2ff; }
.side row:selected image { color: #69d9ff; }
.side, .side list, list.clear { background-color: transparent; }
.side { background-color: #080d18; }
.h1 { font-size: 22px; font-weight: 700; color: #eaf2ff; }
.h2 { font-size: 14px; font-weight: 600; color: #eaf2ff; }
.dim { color: #8493ab; }
.bad { color: #ff9e8a; }
.good { color: #5fe0a2; }
.card { background: #111a2c; border: 1px solid #1a263d; border-radius: 12px; padding: 14px 16px; }
.card.warn { border-color: #6b5426; background: #1d1a1c; }
list.pick { background: #0d1526; }
list.pick row { padding: 8px 12px; }
.popup { background: #0d1526; border: 1px solid #22314e; }
.popup entry { min-height: 38px; border-radius: 10px; }
.app { background: none; border: none; box-shadow: none; border-radius: 10px; padding: 8px 10px; color: #eaf2ff; }
.app:hover, .app:focus { background: #162238; }
.app:disabled { color: #56657d; }
.foot { border-top: 1px solid #1a263d; padding: 8px 10px; }
button { border-radius: 9px; padding: 6px 14px; }
button.flat { padding: 7px 9px; }
button.main { background: #69d9ff; color: #04101c; border-color: #69d9ff; font-weight: 600; box-shadow: none; text-shadow: none; }
button.main:hover { background: #8fe4ff; }
button.main:disabled { background: #1d2b45; color: #8493ab; border-color: #1d2b45; }
check, radio { min-width: 16px; min-height: 16px; background-image: none; background-color: #0d1526; border: 1px solid #5b7299; box-shadow: none; }
check:checked, radio:checked { background-color: #69d9ff; border-color: #69d9ff; color: #04101c; }
switch { background-image: none; background-color: #22314e; border: 1px solid #5b7299; }
switch:checked { background-color: #69d9ff; border-color: #69d9ff; }
switch slider { background-image: none; background-color: #eaf2ff; border-color: #eaf2ff; box-shadow: none; }
scale slider { background-image: none; background-color: #eaf2ff; border-color: #eaf2ff; box-shadow: none; }
progressbar trough, progressbar progress { min-height: 7px; border-radius: 5px; }
flowboxchild { padding: 5px; border-radius: 12px; }
flowboxchild:selected { background: #69d9ff; }
"#;

pub fn style() {
    let p = gtk::CssProvider::new();
    p.load_from_data(CSS.as_bytes()).expect("style");
    if let Some(s) = gtk::gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(&s, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

pub fn cls<W: IsA<gtk::Widget>>(w: W, names: &str) -> W {
    for n in names.split(' ') {
        w.style_context().add_class(n);
    }
    w
}

pub fn label(text: &str, classes: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    l.set_line_wrap(true);
    l.set_max_width_chars(60);
    if classes.is_empty() { l } else { cls(l, classes) }
}

pub fn vbox(gap: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, gap)
}

pub fn hbox(gap: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, gap)
}

pub fn icon(name: &str, px: i32) -> gtk::Image {
    let i = gtk::Image::from_icon_name(Some(name), gtk::IconSize::Button);
    i.set_pixel_size(px);
    i
}

pub fn button(text: &str, main: bool) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    if main { cls(b, "main") } else { b }
}

/// A row with a title, a hint under it and a control on the right.
pub fn row<W: IsA<gtk::Widget>>(title: &str, hint: &str, w: &W) -> gtk::Box {
    let b = cls(hbox(16), "card");
    let t = vbox(2);
    t.set_valign(gtk::Align::Center);
    t.add(&label(title, "h2"));
    if !hint.is_empty() {
        t.add(&label(hint, "dim"));
    }
    b.pack_start(&t, true, true, 0);
    w.set_valign(gtk::Align::Center);
    b.pack_end(w, false, false, 0);
    b
}

pub fn window(title: &str, icon: &str, w: i32, h: i32) -> gtk::Window {
    let win = cls(gtk::Window::new(gtk::WindowType::Toplevel), "orl");
    win.set_title(title);
    win.set_icon_name(Some(icon));
    // Fit small virtual machine screens too.
    let (sw, sh) = screen();
    win.set_default_size(w.min(sw - 20), h.min(sh - 90));
    win.set_position(gtk::WindowPosition::Center);
    win.connect_destroy(|_| gtk::main_quit());
    win
}

pub fn screen() -> (i32, i32) {
    let g = gtk::gdk::Display::default().and_then(|d| d.primary_monitor().or_else(|| d.monitor(0))).map(|m| m.geometry());
    g.map_or((1024, 768), |g| (g.width(), g.height()))
}

pub fn scroll<W: IsA<gtk::Widget>>(w: &W) -> gtk::ScrolledWindow {
    let s = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    s.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    s.add(w);
    s
}

/// A borderless window that closes when you click elsewhere or press Escape.
pub fn popup(w: i32, h: i32, right: bool) -> gtk::Window {
    let win = cls(gtk::Window::new(gtk::WindowType::Toplevel), "popup");
    win.set_decorated(false);
    win.set_skip_taskbar_hint(true);
    win.set_skip_pager_hint(true);
    win.set_keep_above(true);
    win.set_resizable(false);
    win.set_size_request(w, h);
    let (sw, sh) = screen();
    win.move_(if right { sw - w - 8 } else { 8 }, sh - h - 52);
    win.connect_destroy(|_| gtk::main_quit());
    win.connect_key_press_event(|w, e| {
        if e.keyval() == gtk::gdk::keys::constants::Escape {
            w.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    // Only once it has been focused, or it would close while opening.
    let seen = Rc::new(RefCell::new(false));
    let s2 = seen.clone();
    win.connect_focus_in_event(move |_, _| {
        *s2.borrow_mut() = true;
        glib::Propagation::Proceed
    });
    win.connect_focus_out_event(move |w, _| {
        // Pressing a shortcut takes the focus away for a moment too. Closing at once would let
        // that same shortcut open a new menu, so look again a little later.
        if *seen.borrow() {
            let w = w.clone();
            glib::timeout_add_local_once(Duration::from_millis(600), move || {
                if w.is_visible() && !w.is_active() {
                    w.close();
                }
            });
        }
        glib::Propagation::Proceed
    });
    win
}

pub fn out(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd).args(args).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

/// Starts something that outlives this window, and cleans up after it.
pub fn spawn(cmd: &str, args: &[&str]) {
    if let Ok(mut c) = Command::new(cmd).args(args).stdin(Stdio::null()).spawn() {
        std::thread::spawn(move || c.wait());
    }
}

pub enum Msg {
    Line(String),
    Done(bool),
}

/// Runs a command in the background and hands its lines to the window.
pub fn stream(cmd: &[&str], input: Option<String>, f: impl Fn(Msg) + 'static) {
    let (tx, rx) = mpsc::channel();
    let mut c = Command::new(cmd[0]);
    c.args(&cmd[1..]).stdout(Stdio::piped()).stderr(Stdio::null());
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    std::thread::spawn(move || {
        let ok = (|| -> std::io::Result<bool> {
            let mut ch = c.spawn()?;
            if let (Some(s), Some(mut i)) = (input, ch.stdin.take()) {
                i.write_all(s.as_bytes())?;
            }
            for l in BufReader::new(ch.stdout.take().unwrap()).lines().map_while(Result::ok) {
                let _ = tx.send(Msg::Line(l));
            }
            Ok(ch.wait()?.success())
        })();
        let _ = tx.send(Msg::Done(ok.unwrap_or(false)));
    });
    glib::timeout_add_local(Duration::from_millis(80), move || {
        while let Ok(m) = rx.try_recv() {
            let end = matches!(m, Msg::Done(_));
            f(m);
            if end {
                return glib::ControlFlow::Break;
            }
        }
        glib::ControlFlow::Continue
    });
}

pub fn conf(name: &str) -> PathBuf {
    let d = glib::user_config_dir().join("orlithen");
    let _ = std::fs::create_dir_all(&d);
    d.join(name)
}

pub fn is_live() -> bool {
    std::path::Path::new("/run/live/medium").exists() && std::path::Path::new("/run/orlithen-live").exists()
}

pub fn alert(parent: &gtk::Window, text: &str) {
    let d = gtk::MessageDialog::new(Some(parent), gtk::DialogFlags::MODAL, gtk::MessageType::Info, gtk::ButtonsType::Ok, text);
    d.run();
    d.close();
}

/// A searchable list: (id, text). Calls back with the id that was picked.
pub fn picker(items: Vec<(String, String)>, current: &str, height: i32, f: impl Fn(&str) + 'static) -> gtk::Box {
    let b = vbox(8);
    let e = gtk::SearchEntry::new();
    e.set_placeholder_text(Some("Search"));
    let list = cls(gtk::ListBox::new(), "pick");
    let mut chosen = None;
    for (id, text) in &items {
        let r = gtk::ListBoxRow::new();
        r.add(&label(text, ""));
        list.add(&r);
        if id == current {
            chosen = Some(r);
        }
    }
    let items = Rc::new(items);
    let (e2, i2) = (e.clone(), items.clone());
    list.set_filter_func(Some(Box::new(move |r| {
        let q = e2.text().to_lowercase();
        i2.get(r.index() as usize).is_some_and(|(_, t)| t.to_lowercase().contains(q.trim()))
    })));
    let l2 = list.clone();
    e.connect_search_changed(move |_| l2.invalidate_filter());
    if let Some(r) = &chosen {
        list.select_row(Some(r));
    }
    list.connect_row_selected(move |_, r| {
        if let Some((id, _)) = r.and_then(|r| items.get(r.index() as usize)) {
            f(id);
        }
    });
    let s = scroll(&list);
    s.set_size_request(-1, height);
    s.set_shadow_type(gtk::ShadowType::In);
    // Show the current choice instead of the top of the list.
    if let Some(r) = chosen {
        let adj = s.vadjustment();
        let done = std::cell::Cell::new(false);
        list.connect_size_allocate(move |_, _| {
            let a = r.allocation();
            if !done.get() && a.height() > 1 && adj.upper() > adj.page_size() && adj.page_size() > 1.0 {
                done.set(true);
                let v = (f64::from(a.y()) - adj.page_size() / 2.0).max(1.0);
                let adj = adj.clone();
                glib::idle_add_local_once(move || adj.set_value(v));
            }
        });
    }
    b.add(&e);
    b.pack_start(&s, true, true, 0);
    b
}

pub fn timezones() -> Vec<(String, String)> {
    let mut v: Vec<_> = std::fs::read_to_string("/usr/share/zoneinfo/tzdata.zi")
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut p = l.split(' ');
            match p.next()? {
                "Z" => p.next().map(String::from),
                "L" => p.nth(1).map(String::from),
                _ => None,
            }
        })
        .filter(|z| ["Africa/", "America/", "Antarctica/", "Asia/", "Atlantic/", "Australia/", "Europe/", "Indian/", "Pacific/"].iter().any(|r| z.starts_with(r)))
        .map(|z| {
            let t = z.replace('_', " ").replace('/', " / ");
            (z, t)
        })
        .collect();
    v.push(("Etc/UTC".into(), "UTC".into()));
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v.dedup();
    v
}

pub fn timezone() -> String {
    std::fs::read_link("/etc/localtime").ok().and_then(|p| p.to_str()?.split("zoneinfo/").nth(1).map(String::from)).unwrap_or_else(|| "Etc/UTC".into())
}

pub fn keyboards() -> Vec<(String, String)> {
    let s = std::fs::read_to_string("/usr/share/X11/xkb/rules/base.lst").unwrap_or_default();
    let mut v: Vec<_> = s
        .lines()
        .skip_while(|l| !l.starts_with("! layout"))
        .skip(1)
        .take_while(|l| !l.starts_with('!'))
        .filter_map(|l| l.trim().split_once(' '))
        .filter(|(i, _)| *i != "custom")
        .map(|(i, t)| (i.to_string(), t.trim().to_string()))
        .collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    v
}

pub fn keyboard() -> String {
    out("setxkbmap", &["-query"]).lines().find_map(|l| l.strip_prefix("layout:")).map(|s| s.trim().split(',').next().unwrap_or("us").to_string()).unwrap_or_else(|| "us".into())
}

/// Volume of a wpctl device: (0-100, muted). None when there is no such device.
pub fn volume(dev: &str) -> Option<(f64, bool)> {
    let s = out("wpctl", &["get-volume", dev]);
    let v: f64 = s.split_whitespace().nth(1)?.parse().ok()?;
    Some(((v * 100.0).round(), s.contains("MUTED")))
}

/// A slider with a mute button for a sound device.
pub fn volume_row(dev: &'static str, icon_on: &'static str, icon_off: &'static str) -> gtk::Box {
    let b = hbox(10);
    let Some((v, m)) = volume(dev) else {
        b.add(&label("No sound device found", "dim"));
        return b;
    };
    let img = icon(if m { icon_off } else { icon_on }, 20);
    let mute = cls(gtk::Button::new(), "flat");
    mute.add(&img);
    mute.set_tooltip_text(Some("Mute"));
    mute.connect_clicked(move |_| {
        out("wpctl", &["set-mute", dev, "toggle"]);
        let m = volume(dev).is_some_and(|v| v.1);
        img.set_from_icon_name(Some(if m { icon_off } else { icon_on }), gtk::IconSize::Button);
        img.set_pixel_size(20);
    });
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    s.set_value(v);
    s.set_value_pos(gtk::PositionType::Right);
    s.set_digits(0);
    s.set_size_request(220, -1);
    s.connect_value_changed(move |s| spawn("wpctl", &["set-volume", dev, &format!("{:.0}%", s.value())]));
    b.add(&mute);
    b.pack_start(&s, true, true, 0);
    b
}
