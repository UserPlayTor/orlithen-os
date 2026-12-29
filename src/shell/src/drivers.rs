use crate::util::*;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

struct Dev {
    state: String,
    kind: String,
    name: String,
    note: String,
}

fn parse(l: &str) -> Option<Dev> {
    let p: Vec<&str> = l.strip_prefix("DEV ")?.split('\t').collect();
    (p.len() == 5).then(|| Dev { state: p[0].into(), kind: p[1].into(), name: p[2].into(), note: p[3].into() })
}

fn scan() -> Vec<Dev> {
    out("orl", &["--machine", "drivers"]).lines().filter_map(parse).collect()
}

fn icon_for(kind: &str) -> &'static str {
    match kind {
        "display" => "video-display",
        "wifi" => "network-wireless",
        "network" => "network-wired",
        "sound" => "audio-card",
        "disk" => "drive-harddisk",
        "printer" => "printer",
        "bluetooth" => "bluetooth",
        "gamepad" => "input-gaming",
        "camera" => "camera-web",
        "input" => "input-keyboard",
        _ => "drive-removable-media-usb",
    }
}

/// Runs at login and whenever something is plugged in. Quiet unless there's
/// something new that a driver would help with.
pub fn check() {
    let need: Vec<Dev> = scan().into_iter().filter(|d| d.state == "need").collect();
    let seen_file = conf("drivers-seen");
    let seen = std::fs::read_to_string(&seen_file).unwrap_or_default();
    let new: Vec<&Dev> = need.iter().filter(|d| !seen.lines().any(|s| s == d.name)).collect();
    if new.is_empty() {
        return;
    }
    let names: Vec<&str> = need.iter().map(|d| d.name.as_str()).collect();
    let _ = std::fs::write(&seen_file, format!("{}\n{}\n", seen.trim_end(), new.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join("\n")).trim_start());
    let text = if is_live() { format!("{}. You can add it after installing Orlithen OS.", names.join(", ")) } else { format!("{}. Click to install.", names.join(", ")) };
    let answer = out("notify-send", &["-a", "Drivers", "-i", "orlithen-drivers", "-t", "20000", "-A", "default=Open Drivers", "A driver is available", &text]);
    if answer.trim() == "default" {
        spawn("orlithen-drivers", &[]);
    }
}

struct Ui {
    list: gtk::Box,
    title: gtk::Label,
    sub: gtk::Label,
    go: gtk::Button,
    again: gtk::Button,
    bar: gtk::ProgressBar,
    note: gtk::Label,
    busy: Cell<bool>,
}

pub fn open() {
    let win = window("Drivers", "orlithen-drivers", 700, 600);
    let b = vbox(0);
    let top = hbox(16);
    top.set_border_width(22);
    let t = vbox(3);
    let title = label("Checking your devices...", "h1");
    let sub = label("", "dim");
    t.add(&title);
    t.add(&sub);
    top.pack_start(&t, true, true, 0);
    let again = button("Scan again", false);
    let go = button("Install all", true);
    for x in [&again, &go] {
        x.set_valign(gtk::Align::Center);
        top.add(x);
    }
    b.add(&top);
    let list = vbox(8);
    list.set_margin_start(22);
    list.set_margin_end(22);
    list.set_margin_bottom(16);
    b.pack_start(&scroll(&list), true, true, 0);
    let foot = cls(vbox(8), "foot");
    let note = label("", "");
    let bar = gtk::ProgressBar::new();
    foot.add(&note);
    foot.add(&bar);
    foot.set_border_width(12);
    b.pack_end(&foot, false, false, 0);
    win.add(&b);
    let ui = Rc::new(Ui { list, title, sub, go: go.clone(), again: again.clone(), bar, note, busy: Cell::new(false) });
    let u = ui.clone();
    again.connect_clicked(move |_| fill(&u));
    let u = ui.clone();
    let restart = Rc::new(Cell::new(false));
    go.connect_clicked(move |_| {
        if restart.get() {
            spawn("/usr/lib/orlithen/power", &["restart"]);
        } else {
            install(&u, &restart);
        }
    });
    let u = ui.clone();
    win.connect_delete_event(move |w, _| {
        if u.busy.get() {
            alert(w, "Drivers are being installed. Please wait until it's done.");
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    win.show_all();
    foot.hide();
    fill(&ui);
}

fn fill(ui: &Ui) {
    ui.list.foreach(|w| ui.list.remove(w));
    let all = scan();
    let need = all.iter().filter(|d| d.state == "need").count();
    ui.title.set_text(&match need {
        0 => "Your devices are ready".to_string(),
        1 => "1 driver to install".into(),
        n => format!("{n} drivers to install"),
    });
    ui.sub.set_text(match (need, is_live()) {
        (0, _) => "Everything that needs a driver has one.",
        (_, true) => "You can add these after you install Orlithen OS to the disk.",
        _ => "This needs the internet, your password and a restart.",
    });
    ui.go.set_visible(need > 0 && !is_live());
    let mut last = "";
    for d in &all {
        if d.state != last {
            let h = label(
                match d.state.as_str() {
                    "need" => "To install",
                    "unknown" => "Not recognised",
                    _ => "Working",
                },
                "dim",
            );
            h.set_margin_top(if last.is_empty() { 0 } else { 10 });
            ui.list.add(&h);
            last = &d.state;
        }
        let r = cls(hbox(14), if d.state == "need" { "card warn" } else { "card" });
        r.add(&icon(icon_for(&d.kind), 32));
        let t = vbox(2);
        t.add(&label(&d.name, "h2"));
        t.add(&label(&d.note, "dim"));
        r.pack_start(&t, true, true, 0);
        if d.state == "works" {
            r.pack_end(&cls(icon("object-select-symbolic", 18), "good"), false, false, 0);
        }
        ui.list.add(&r);
    }
    if all.is_empty() {
        ui.list.add(&label("I couldn't read the device list.", "bad"));
    }
    ui.list.show_all();
}

fn install(ui: &Rc<Ui>, restart: &Rc<Cell<bool>>) {
    ui.busy.set(true);
    ui.go.set_sensitive(false);
    ui.again.set_sensitive(false);
    ui.note.style_context().remove_class("bad");
    ui.note.set_text("Starting...");
    ui.bar.set_fraction(0.0);
    if let Some(p) = ui.note.parent() {
        p.show_all();
    }
    let (u, r) = (ui.clone(), restart.clone());
    let ends = RefCell::new((String::new(), String::new()));
    stream(&["pkexec", "/usr/bin/orl", "--machine", "drivers", "install"], None, move |m| match m {
        Msg::Line(l) => {
            if let Some((p, t)) = l.strip_prefix("PROGRESS ").and_then(|x| x.split_once(' ')) {
                u.bar.set_fraction(p.parse::<f64>().unwrap_or(0.0) / 100.0);
                u.note.set_text(t);
            } else if let Some(t) = l.strip_prefix("SAY ") {
                ends.borrow_mut().0 = t.into();
                u.note.set_text(t);
            } else if let Some(t) = l.strip_prefix("ERROR ") {
                ends.borrow_mut().1 = t.into();
            }
        }
        Msg::Done(ok) => {
            u.busy.set(false);
            u.again.set_sensitive(true);
            u.go.set_sensitive(true);
            u.bar.hide();
            let e = ends.borrow();
            if ok {
                fill(&u);
                u.note.set_text(&e.0);
                r.set(true);
                u.go.set_label("Restart now");
                u.go.show();
            } else {
                u.note.style_context().add_class("bad");
                u.note.set_text(if e.1.is_empty() { "Cancelled. Nothing was changed." } else { &e.1 });
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn line() {
        let d = super::parse("DEV need\tdisplay\tNVIDIA GeForce RTX 4070\tWorks, but slowly\tnvidia").unwrap();
        assert_eq!((d.state.as_str(), d.kind.as_str(), d.name.as_str()), ("need", "display", "NVIDIA GeForce RTX 4070"));
        assert!(super::parse("ERROR x").is_none());
    }
}
