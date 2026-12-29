use crate::util::*;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

/// Good starting points: package, name, what it is, icon.
const PICKS: &[(&str, &str, &str, &str)] = &[
    ("firefox", "Firefox", "Web browser from Mozilla", "firefox"),
    ("vlc", "VLC", "Plays almost any video or music", "vlc"),
    ("libreoffice-gtk3", "LibreOffice", "Documents, spreadsheets and slides", "libreoffice-startcenter"),
    ("gimp", "GIMP", "Edit photos and pictures", "gimp"),
    ("inkscape", "Inkscape", "Draw logos and illustrations", "inkscape"),
    ("krita", "Krita", "Digital painting", "krita"),
    ("blender", "Blender", "3D modelling and animation", "blender"),
    ("audacity", "Audacity", "Record and edit sound", "audacity"),
    ("obs-studio", "OBS Studio", "Record or stream your screen", "obs"),
    ("keepassxc", "KeePassXC", "Keep passwords safe", "keepassxc"),
    ("geany", "Geany", "Light code editor", "geany"),
    ("supertuxkart", "SuperTuxKart", "Kart racing game", "supertuxkart"),
    ("0ad", "0 A.D.", "Ancient warfare strategy game", "0ad"),
    ("gnome-calculator", "Calculator", "Simple and scientific sums", "accessories-calculator"),
];

struct Ui {
    win: gtk::Window,
    list: gtk::ListBox,
    title: gtk::Label,
    note: gtk::Label,
    bar: gtk::ProgressBar,
    foot: gtk::Box,
    busy: Cell<bool>,
    buttons: RefCell<Vec<gtk::Button>>,
}

pub fn open(arg: &str) {
    let win = window("Software", "orlithen-software", 780, 600);
    let b = vbox(0);
    let top = hbox(10);
    top.set_border_width(16);
    let e = gtk::SearchEntry::new();
    e.set_placeholder_text(Some("Search for an app and press Enter"));
    top.pack_start(&e, true, true, 0);
    let up = button("Update everything", false);
    top.add(&up);
    b.add(&top);
    let title = label("Good places to start", "h1");
    title.set_margin_start(18);
    title.set_margin_bottom(10);
    b.add(&title);
    let list = cls(gtk::ListBox::new(), "clear");
    list.set_selection_mode(gtk::SelectionMode::None);
    b.pack_start(&scroll(&list), true, true, 0);
    let foot = cls(vbox(8), "foot");
    let note = label("", "");
    note.set_margin_start(8);
    let bar = gtk::ProgressBar::new();
    bar.set_margin_start(8);
    bar.set_margin_end(8);
    bar.set_margin_bottom(6);
    foot.add(&note);
    foot.add(&bar);
    b.pack_end(&foot, false, false, 0);
    win.add(&b);
    let ui = Rc::new(Ui { win: win.clone(), list, title, note, bar, foot, busy: Cell::new(false), buttons: RefCell::new(vec![up.clone()]) });
    picks(&ui);
    let u = ui.clone();
    e.connect_activate(move |e| {
        let q = e.text().trim().to_string();
        if !u.busy.get() {
            if q.is_empty() { picks(&u) } else { search(&u, &q) }
        }
    });
    let u = ui.clone();
    up.connect_clicked(move |_| work(&u, &["update"], "Checking for updates"));
    // Closing half way would leave the work running with nobody told.
    let u = ui.clone();
    win.connect_delete_event(move |w, _| {
        if u.busy.get() {
            alert(w, "Still working. This window can be closed when it's done.");
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    win.show_all();
    ui.foot.hide();
    if arg == "update" {
        work(&ui, &["update"], "Checking for updates");
    }
}

fn clear(ui: &Ui) {
    ui.list.foreach(|w| ui.list.remove(w));
    ui.buttons.borrow_mut().truncate(1);
}

fn installed() -> HashSet<String> {
    out("dpkg-query", &["-W", "-f=${db:Status-Abbrev}|${Package}\n"]).lines().filter_map(|l| l.strip_prefix("ii |")).map(String::from).collect()
}

fn picks(ui: &Rc<Ui>) {
    clear(ui);
    ui.title.set_text("Good places to start");
    let have = installed();
    for (p, n, d, i) in PICKS {
        add(ui, p, n, d, i, have.contains(*p));
    }
    ui.list.show_all();
}

fn add(ui: &Rc<Ui>, pkg: &str, name: &str, about: &str, ic: &str, have: bool) {
    let h = cls(hbox(14), "card");
    h.set_margin_start(16);
    h.set_margin_end(16);
    h.set_margin_bottom(8);
    let theme = gtk::IconTheme::default();
    let known = theme.is_some_and(|t| t.has_icon(ic));
    h.add(&icon(if known { ic } else { "package-x-generic" }, 40));
    let t = vbox(2);
    t.set_valign(gtk::Align::Center);
    t.add(&label(name, "h2"));
    let d = label(about, "dim");
    d.set_line_wrap(false);
    d.set_ellipsize(gtk::pango::EllipsizeMode::End);
    t.add(&d);
    h.pack_start(&t, true, true, 0);
    let b = button(if have { "Remove" } else { "Install" }, !have);
    b.set_valign(gtk::Align::Center);
    let (u, p, n) = (ui.clone(), pkg.to_string(), name.to_string());
    b.connect_clicked(move |_| {
        if have {
            let d = gtk::MessageDialog::new(Some(&u.win), gtk::DialogFlags::MODAL, gtk::MessageType::Question, gtk::ButtonsType::OkCancel, &format!("Remove {n}?"));
            let yes = d.run() == gtk::ResponseType::Ok;
            d.close();
            if !yes {
                return;
            }
        }
        work(&u, &[if have { "remove" } else { "install" }, &p], &format!("{} {n}", if have { "Removing" } else { "Installing" }));
    });
    ui.buttons.borrow_mut().push(b.clone());
    h.pack_end(&b, false, false, 0);
    let r = gtk::ListBoxRow::new();
    r.set_activatable(false);
    r.add(&h);
    ui.list.add(&r);
}

fn busy(ui: &Ui, on: bool) {
    ui.busy.set(on);
    for b in ui.buttons.borrow().iter() {
        b.set_sensitive(!on);
    }
}

fn search(ui: &Rc<Ui>, q: &str) {
    busy(ui, true);
    ui.title.set_text("Searching...");
    ui.foot.hide();
    clear(ui);
    let mut cmd = vec!["orl", "--machine", "search"];
    cmd.extend(q.split_whitespace().filter(|w| !w.starts_with('-')));
    let (u, q) = (ui.clone(), q.to_string());
    let (n, err) = (Cell::new(0), RefCell::new(String::new()));
    stream(&cmd, None, move |m| match m {
        Msg::Line(l) => {
            if let Some(h) = l.strip_prefix("HIT ") {
                let p: Vec<_> = h.splitn(3, '\t').collect();
                if p.len() == 3 {
                    add(&u, p[0], p[0], p[2], p[0], p[1] == "1");
                    n.set(n.get() + 1);
                }
            } else if let Some(e) = l.strip_prefix("ERROR ") {
                *err.borrow_mut() = e.into();
            }
        }
        Msg::Done(_) => {
            busy(&u, false);
            u.title.set_text(&if !err.borrow().is_empty() {
                err.borrow().clone()
            } else if n.get() == 0 {
                format!("Nothing found for \"{q}\"")
            } else {
                format!("Results for \"{q}\"")
            });
            u.list.show_all();
        }
    });
}

/// Once a day, quietly: says so when there's something to update.
pub fn check() {
    let off = |f: &str| std::fs::read_to_string(conf(f)).is_ok_and(|s| s.trim() == "off");
    let older = |f: &str, hours: u64| std::fs::metadata(conf(f)).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|d| d.as_secs() > hours * 3600);
    if is_live() || off("update-news") || !older("updates-checked", 20) {
        return;
    }
    // A phone's hotspot and other limited connections are not for this.
    if out("nmcli", &["-g", "GENERAL.METERED", "device", "show"]).lines().any(|l| l.starts_with("yes")) {
        return;
    }
    let found = out("orl", &["--machine", "check"]);
    let Some((n, apps)) = found.lines().find_map(|l| l.strip_prefix("UPDATES ")?.split_once('\t')) else { return };
    let _ = std::fs::write(conf("updates-checked"), "");
    let n: usize = n.parse().unwrap_or(0);
    let told = std::fs::read_to_string(conf("updates-told")).unwrap_or_default();
    // Something new from Orlithen is news at once; the rest every three days at most.
    if (n == 0 && apps.is_empty()) || (told.trim() == apps && !older("updates-told", 72)) {
        return;
    }
    let _ = std::fs::write(conf("updates-told"), apps);
    let answer = out("notify-send", &["-a", "Software", "-i", "orlithen-software", "-t", "20000", "-A", "default=Update", "Updates are available", &news(n, apps)]);
    if answer.trim() == "default" {
        spawn("orlithen-software", &["update"]);
    }
}

fn news(n: usize, apps: &str) -> String {
    let mut v: Vec<String> = apps.split(", ").filter_map(|a| a.split_once(' ')).map(|(p, ver)| {
        let name = match p { "orlithen-desktop" => "Orlithen OS", "orlithen" => "Orlithen Browser", "orlithen-connect" => "Orlithen Connect", "orlithen-play" => "Orlithen Play", "hollowmere-asylum" => "Hollowmere Asylum", o => o };
        format!("{name} {ver}")
    }).collect();
    if n > 0 {
        v.push(format!("{n} system and app update{}", if n == 1 { "" } else { "s" }));
    }
    format!("{}. Click to install.", v.join(", "))
}

#[test]
fn update_news() {
    assert_eq!(news(1, ""), "1 system and app update. Click to install.");
    assert_eq!(news(12, "orlithen-desktop 0.4.3, hollowmere-asylum 1.0.1"), "Orlithen OS 0.4.3, Hollowmere Asylum 1.0.1, 12 system and app updates. Click to install.");
}

/// Some updates only work after a restart, which is easy to miss in a line of text.
fn restart(ui: &Ui) {
    if !std::path::Path::new("/run/reboot-required").exists() {
        return;
    }
    let win = ui.foot.toplevel().and_then(|w| w.downcast::<gtk::Window>().ok());
    let d = gtk::MessageDialog::new(win.as_ref(), gtk::DialogFlags::MODAL, gtk::MessageType::Info, gtk::ButtonsType::None, "Restart to finish the update.\n\nSave your work first. Until you restart, the old version keeps running.");
    d.add_button("Later", gtk::ResponseType::Cancel);
    d.add_button("Restart now", gtk::ResponseType::Accept);
    let r = d.run();
    d.close();
    if r == gtk::ResponseType::Accept {
        spawn("/usr/lib/orlithen/power", &["restart"]);
    }
}

fn work(ui: &Rc<Ui>, args: &[&str], doing: &str) {
    if ui.busy.get() {
        return;
    }
    busy(ui, true);
    ui.foot.show_all();
    ui.bar.set_fraction(0.0);
    ui.note.set_text(doing);
    ui.note.style_context().remove_class("bad");
    let mut cmd = vec!["pkexec", "/usr/bin/orl", "--machine"];
    cmd.extend(args);
    let updating = args.first() == Some(&"update");
    let (u, doing) = (ui.clone(), doing.to_string());
    let last = RefCell::new(String::new());
    let err = RefCell::new(String::new());
    stream(&cmd, None, move |m| match m {
        Msg::Line(l) => {
            if let Some((p, t)) = l.strip_prefix("PROGRESS ").and_then(|x| x.split_once(' ')) {
                u.bar.set_fraction(p.parse::<f64>().unwrap_or(0.0) / 100.0);
                u.note.set_text(&format!("{doing}: {t}"));
            } else if let Some(t) = l.strip_prefix("SAY ") {
                *last.borrow_mut() = t.into();
                u.note.set_text(t);
            } else if let Some(t) = l.strip_prefix("ERROR ") {
                *err.borrow_mut() = t.into();
            }
        }
        Msg::Done(ok) => {
            busy(&u, false);
            u.bar.hide();
            if ok {
                u.note.set_text(&last.borrow());
                if u.title.text() == "Good places to start" {
                    picks(&u);
                } else if let Some(q) = u.title.text().strip_prefix("Results for \"").and_then(|t| t.strip_suffix('"')) {
                    let note = u.note.text().to_string();
                    search(&u, q);
                    u.foot.show();
                    u.note.set_text(&note);
                }
                if updating {
                    restart(&u);
                }
            } else {
                u.note.style_context().add_class("bad");
                u.note.set_text(if err.borrow().is_empty() { "Cancelled. Nothing was changed.".into() } else { err.borrow().clone() }.as_str());
            }
        }
    });
}
