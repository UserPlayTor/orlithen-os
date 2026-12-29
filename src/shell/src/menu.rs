use crate::util::*;
use gio::prelude::*;
use gtk::prelude::*;
use std::rc::Rc;

const FIRST: &[&str] = &["app.orlithen.Browser", "Orlithen Connect", "thunar", "xfce4-terminal", "orlithen-software", "orlithen-drivers", "orlithen-settings", "org.xfce.mousepad"];

/// Plain names for the everyday apps: desktop file, name, icon.
const NAMES: &[(&str, &str, &str)] = &[
    ("app.orlithen.Browser", "Orlithen Browser", ""),
    ("thunar", "Files", "system-file-manager"),
    ("xfce4-terminal", "Terminal", ""),
    ("org.xfce.mousepad", "Text editor", ""),
    ("org.xfce.ristretto", "Pictures", ""),
    ("xfce4-taskmanager", "Task manager", ""),
    ("xfce4-screenshooter", "Screenshot", ""),
    ("xarchiver", "Archives", ""),
];

struct App {
    info: gio::AppInfo,
    name: String,
    icon: &'static str,
    text: String,
}

fn apps() -> Vec<App> {
    let mut v: Vec<App> = gio::AppInfo::all()
        .into_iter()
        .filter(|a| a.should_show())
        .map(|i| {
            let id = i.id().unwrap_or_default();
            let ours = NAMES.iter().find(|n| id.trim_end_matches(".desktop") == n.0);
            let full = i.display_name().to_string();
            let name = ours.map_or(full.clone(), |n| n.1.to_string());
            let text = format!("{name} {} {} {}", full, i.description().unwrap_or_default(), i.executable().display()).to_lowercase();
            App { info: i, name, icon: ours.map_or("", |n| n.2), text }
        })
        .collect();
    let place = |a: &App| {
        let id = a.info.id().unwrap_or_default();
        FIRST.iter().position(|f| id.trim_end_matches(".desktop").eq_ignore_ascii_case(f)).unwrap_or(FIRST.len())
    };
    v.sort_by(|a, b| place(a).cmp(&place(b)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    v
}

pub fn open() {
    let (_, sh) = screen();
    let win = popup(400, 560.min(sh - 70), false);
    let b = vbox(0);
    let e = gtk::SearchEntry::new();
    e.set_placeholder_text(Some("Search apps"));
    e.set_margin_start(12);
    e.set_margin_end(12);
    e.set_margin_top(12);
    e.set_margin_bottom(8);
    b.add(&e);

    let list = cls(gtk::ListBox::new(), "clear");
    list.set_activate_on_single_click(true);
    let apps = Rc::new(apps());
    for a in apps.iter() {
        let h = hbox(12);
        h.set_border_width(7);
        h.set_margin_start(8);
        let img = match a.info.icon() {
            _ if !a.icon.is_empty() => icon(a.icon, 32),
            Some(i) => gtk::Image::from_gicon(&i, gtk::IconSize::Dnd),
            None => icon("application-x-executable", 32),
        };
        img.set_pixel_size(32);
        h.add(&img);
        let l = label(&a.name, "");
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        l.set_line_wrap(false);
        h.pack_start(&l, true, true, 0);
        let r = gtk::ListBoxRow::new();
        r.add(&h);
        list.add(&r);
    }
    let (e2, a2) = (e.clone(), apps.clone());
    list.set_filter_func(Some(Box::new(move |r| {
        let q = e2.text().to_lowercase();
        a2.get(r.index() as usize).is_some_and(|a| q.split_whitespace().all(|w| a.text.contains(w)))
    })));
    let first = {
        let list = list.clone();
        move || (0..).map_while(|i| list.row_at_index(i)).find(|r| r.is_child_visible())
    };
    let (l2, f2) = (list.clone(), first.clone());
    e.connect_search_changed(move |_| {
        l2.invalidate_filter();
        l2.select_row(f2().as_ref());
    });
    let l3 = list.clone();
    e.connect_activate(move |_| {
        l3.invalidate_filter();
        if let Some(r) = l3.selected_row().filter(|r| r.is_child_visible()).or_else(&first) {
            r.activate();
        }
    });
    let w = win.clone();
    list.connect_row_activated(move |_, r| {
        if let Some(a) = apps.get(r.index() as usize) {
            let ctx = gtk::gdk::Display::default().and_then(|d| d.app_launch_context());
            if let Err(e) = a.info.launch(&[], ctx.as_ref()) {
                spawn("notify-send", &["Couldn't open this app", &e.to_string()]);
            }
        }
        w.close();
    });
    b.pack_start(&scroll(&list), true, true, 0);

    let foot = cls(hbox(4), "foot");
    let user = hbox(10);
    user.set_margin_start(8);
    user.add(&icon("avatar-default-symbolic", 18));
    let real = glib::real_name().to_string_lossy().into_owned();
    let who = if real.is_empty() || real == "Unknown" { glib::user_name().to_string_lossy().into_owned() } else { real };
    user.add(&label(&who, ""));
    foot.pack_start(&user, true, true, 0);
    let mut items: Vec<(&str, &str, &str, &str)> = vec![
        ("Settings", "emblem-system-symbolic", "orlithen-settings", ""),
        ("Log out", "system-log-out-symbolic", "/usr/lib/orlithen/power", "logout"),
        ("Restart", "system-reboot-symbolic", "/usr/lib/orlithen/power", "restart"),
        ("Shut down", "system-shutdown-symbolic", "/usr/lib/orlithen/power", "off"),
    ];
    if !is_live() {
        items.insert(1, ("Lock", "system-lock-screen-symbolic", "/usr/lib/orlithen/power", "lock"));
    }
    for (tip, ic, cmd, arg) in items {
        let x = cls(cls(gtk::Button::new(), "app"), "flat");
        x.add(&icon(ic, 18));
        x.set_tooltip_text(Some(tip));
        let w = win.clone();
        x.connect_clicked(move |_| {
            spawn(cmd, if arg.is_empty() { &[] } else { std::slice::from_ref(&arg) });
            w.close();
        });
        foot.add(&x);
    }
    b.pack_end(&foot, false, false, 0);
    win.add(&b);
    win.show_all();
    win.present();
    e.grab_focus();
}
