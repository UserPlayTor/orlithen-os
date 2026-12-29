use crate::util::*;
use gtk::prelude::*;
use std::fs;

pub fn open(page: &str) {
    let win = window("Settings", "orlithen-settings", 860, 580);
    let side = cls(vbox(0), "side");
    side.set_size_request(200, -1);
    let nav = cls(gtk::ListBox::new(), "clear");
    nav.set_margin_top(12);
    side.add(&nav);
    let stack = gtk::Stack::new();
    let pages: [(&str, &str, &str, gtk::Box); 9] = [
        ("display", "Display", "video-display-symbolic", display()),
        ("wallpaper", "Wallpaper", "preferences-desktop-wallpaper-symbolic", wallpaper(&win)),
        ("sound", "Sound", "audio-volume-high-symbolic", sound()),
        ("gaming", "Gaming", "input-gaming-symbolic", gaming(&win)),
        ("network", "Network", "network-wired-symbolic", network()),
        ("keyboard", "Keyboard", "input-keyboard-symbolic", keyboard_page()),
        ("time", "Date and time", "preferences-system-time-symbolic", time(&win)),
        ("account", "Account", "avatar-default-symbolic", account()),
        ("about", "About", "help-about-symbolic", about(&win)),
    ];
    let mut start = 0;
    let mut ids = Vec::new();
    for (i, (id, title, ic, body)) in pages.into_iter().enumerate() {
        let h = hbox(12);
        h.add(&icon(ic, 18));
        h.add(&label(title, ""));
        nav.add(&h);
        let p = vbox(14);
        p.set_border_width(26);
        p.add(&label(title, "h1"));
        p.pack_start(&body, true, true, 0);
        stack.add_named(&scroll(&p), id);
        if id == page {
            start = i as i32;
        }
        ids.push(id);
    }
    let s = stack.clone();
    nav.connect_row_selected(move |_, r| {
        if let Some(r) = r {
            s.set_visible_child_name(ids[r.index() as usize]);
        }
    });
    let b = hbox(0);
    b.add(&side);
    b.pack_start(&stack, true, true, 0);
    win.add(&b);
    win.show_all();
    nav.select_row(nav.row_at_index(start).as_ref());
}

/// Reads `xrandr -q`: the first screen, its sizes with refresh rates, and what's in use.
fn modes(q: &str) -> (String, Vec<(String, Vec<String>)>, Option<(String, String)>) {
    let (mut output, mut list, mut now) = (String::new(), Vec::new(), None);
    for l in q.lines() {
        if l.contains(" connected") && output.is_empty() {
            output = l.split(' ').next().unwrap_or("").into();
        } else if l.starts_with("   ") && !output.is_empty() {
            let mut w = l.split_whitespace();
            let mode = w.next().unwrap_or("");
            if !mode.contains('x') || mode.ends_with('i') {
                continue;
            }
            let mut rates: Vec<String> = Vec::new();
            for r in w {
                let clean = r.trim_end_matches(['*', '+']);
                if clean.is_empty() {
                    continue;
                }
                if r.contains('*') {
                    now = Some((mode.to_string(), clean.to_string()));
                }
                rates.push(clean.into());
            }
            list.push((mode.to_string(), rates));
        } else if l.contains("connected") && !output.is_empty() {
            break;
        }
    }
    (output, list, now)
}

fn display() -> gtk::Box {
    let b = vbox(10);
    let (output, list, now) = modes(&out("xrandr", &["-q"]));
    let size = gtk::ComboBoxText::new();
    for (m, _) in &list {
        size.append(Some(m), &m.replace('x', " x "));
    }
    let rate = gtk::ComboBoxText::new();
    let list = std::rc::Rc::new(list);
    let rates = {
        let (rate, list) = (rate.clone(), list.clone());
        move |mode: &str, pick: Option<&str>| {
            rate.remove_all();
            if let Some((_, r)) = list.iter().find(|(m, _)| m == mode) {
                for x in r {
                    rate.append(Some(x), &format!("{:.0} Hz", x.parse::<f64>().unwrap_or(0.0)));
                }
                // Without a choice, the fastest one: that's what a gaming screen is for.
                let best = r.iter().max_by(|a, b| a.parse::<f64>().unwrap_or(0.0).total_cmp(&b.parse().unwrap_or(0.0)));
                rate.set_active_id(pick.or(best.map(String::as_str)));
            }
        }
    };
    if let Some((m, r)) = &now {
        size.set_active_id(Some(m));
        rates(m, Some(r));
    }
    let filling = std::rc::Rc::new(std::cell::Cell::new(false));
    let apply = {
        let (size, rate) = (size.clone(), rate.clone());
        move || {
            if let (Some(m), Some(r)) = (size.active_id(), rate.active_id()) {
                out("xrandr", &["--output", &output, "--mode", &m, "--rate", &r]);
                let _ = fs::write(conf("display"), format!("{output} {m} {r}\n"));
            }
        }
    };
    let (f, ap) = (filling.clone(), apply.clone());
    size.connect_changed(move |c| {
        if let Some(m) = c.active_id() {
            f.set(true);
            rates(&m, None);
            f.set(false);
            ap();
        }
    });
    rate.connect_changed(move |_| {
        if !filling.get() {
            apply();
        }
    });
    b.add(&row("Screen size", "In VirtualBox, resizing the window changes this for you.", &size));
    b.add(&row("Refresh rate", "Higher is smoother in games, if your screen supports it.", &rate));

    let scale = gtk::ComboBoxText::new();
    for (id, t) in [("96", "Normal"), ("120", "Large"), ("144", "Extra large")] {
        scale.append(Some(id), t);
    }
    let cur = fs::read_to_string(conf("dpi")).unwrap_or_default();
    scale.set_active_id(Some(if cur.trim().is_empty() { "96" } else { cur.trim() }));
    scale.connect_changed(|c| {
        if let Some(d) = c.active_id() {
            let _ = fs::write(conf("dpi"), format!("{d}\n"));
        }
    });
    b.add(&row("Text size", "Applies the next time you log in.", &scale));

    let off = gtk::ComboBoxText::new();
    for (id, t) in [("1", "1 minute"), ("5", "5 minutes"), ("10", "10 minutes"), ("15", "15 minutes"), ("30", "30 minutes"), ("60", "1 hour"), ("120", "2 hours"), ("0", "Never")] {
        off.append(Some(id), t);
    }
    let cur = fs::read_to_string(conf("screen-off")).unwrap_or_default();
    if !off.set_active_id(Some(cur.trim())) {
        off.set_active_id(Some("15"));
    }
    off.connect_changed(|c| {
        if let Some(m) = c.active_id() {
            let _ = fs::write(conf("screen-off"), format!("{m}\n"));
            out("/usr/lib/orlithen/screen-off", &[]);
        }
    });
    b.add(&row("Turn off the screen", "After this long without using the mouse or keyboard. The computer itself stays on.", &off));
    b
}

fn wallpaper(win: &gtk::Window) -> gtk::Box {
    let b = vbox(12);
    let flow = gtk::FlowBox::new();
    flow.set_max_children_per_line(3);
    flow.set_min_children_per_line(2);
    flow.set_valign(gtk::Align::Start);
    let mut files: Vec<_> = fs::read_dir("/usr/share/backgrounds/orlithen").into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.sort();
    for f in &files {
        if let Ok(p) = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(f, 176, 99, true) {
            flow.add(&gtk::Image::from_pixbuf(Some(&p)));
        }
    }
    flow.connect_child_activated(move |_, c| {
        if let Some(f) = files.get(c.index() as usize) {
            set_wallpaper(f);
        }
    });
    b.add(&flow);
    let own = button("Choose a picture...", false);
    own.set_halign(gtk::Align::Start);
    let w = win.clone();
    own.connect_clicked(move |_| {
        let d = gtk::FileChooserDialog::with_buttons(
            Some("Choose a picture"),
            Some(&w),
            gtk::FileChooserAction::Open,
            &[("Cancel", gtk::ResponseType::Cancel), ("Use picture", gtk::ResponseType::Accept)],
        );
        let f = gtk::FileFilter::new();
        f.add_pixbuf_formats();
        d.set_filter(&f);
        if d.run() == gtk::ResponseType::Accept {
            if let Some(f) = d.filename() {
                set_wallpaper(&f);
            }
        }
        d.close();
    });
    b.add(&own);
    b
}

fn set_wallpaper(f: &std::path::Path) {
    let _ = fs::write(conf("wallpaper"), f.to_string_lossy().as_bytes());
    spawn("/usr/lib/orlithen/wallpaper", &[]);
}

fn sound() -> gtk::Box {
    let b = vbox(10);
    b.add(&row("Speakers", "", &volume_row("@DEFAULT_AUDIO_SINK@", "audio-volume-high-symbolic", "audio-volume-muted-symbolic")));
    b.add(&row("Microphone", "", &volume_row("@DEFAULT_AUDIO_SOURCE@", "audio-input-microphone-symbolic", "microphone-sensitivity-muted-symbolic")));
    b
}

/// What people paste into a game's launch options in Steam.
const LAUNCH: &str = "gamemoderun %command%";

fn installed(p: &str) -> bool {
    out("dpkg-query", &["-W", "-f=${db:Status-Abbrev}", p]).starts_with("ii")
}

fn switch(file: &'static str, on: bool, f: impl Fn(bool) + 'static) -> gtk::Switch {
    let s = gtk::Switch::new();
    s.set_active(on);
    s.connect_state_set(move |_, v| {
        let _ = fs::write(conf(file), if v { "on\n" } else { "off\n" });
        f(v);
        glib::Propagation::Proceed
    });
    s
}

fn is(file: &str, default: bool) -> bool {
    match fs::read_to_string(conf(file)).unwrap_or_default().trim() {
        "on" => true,
        "off" => false,
        _ => default,
    }
}

fn gaming(win: &gtk::Window) -> gtk::Box {
    let b = vbox(10);
    if installed("orlithen-play") {
        let p = button("Open", true);
        p.connect_clicked(|_| spawn("orlithen-play", &[]));
        b.add(&row("Orlithen Play", "All your games in one place, tuned for your computer.", &p));
    }
    let ready = installed("steam-installer") && installed("gamemode");
    let go = button(if ready { "Open Steam" } else { "Set up" }, true);
    go.set_sensitive(!is_live());
    let note = label("", "dim");
    let bar = gtk::ProgressBar::new();
    let (w, n, p) = (win.clone(), note.clone(), bar.clone());
    let done = std::rc::Rc::new(std::cell::Cell::new(ready));
    go.connect_clicked(move |go| {
        if done.get() {
            spawn("/usr/games/steam", &[]);
            return;
        }
        go.set_sensitive(false);
        n.show();
        p.show();
        n.set_text("Starting...");
        let (go, n, p, w, done) = (go.clone(), n.clone(), p.clone(), w.clone(), done.clone());
        let err = std::cell::RefCell::new(String::new());
        stream(&["pkexec", "/usr/bin/orl", "--machine", "gaming"], None, move |m| match m {
            Msg::Line(l) => {
                if let Some((x, t)) = l.strip_prefix("PROGRESS ").and_then(|x| x.split_once(' ')) {
                    p.set_fraction(x.parse::<f64>().unwrap_or(0.0) / 100.0);
                    n.set_text(t);
                } else if let Some(t) = l.strip_prefix("SAY ") {
                    n.set_text(t);
                } else if let Some(t) = l.strip_prefix("ERROR ") {
                    *err.borrow_mut() = t.into();
                }
            }
            Msg::Done(ok) => {
                p.hide();
                go.set_sensitive(true);
                if ok {
                    done.set(true);
                    go.set_label("Open Steam");
                } else {
                    n.set_text("");
                    let e = err.borrow();
                    alert(&w, if e.is_empty() { "Cancelled. Nothing was changed." } else { &e });
                }
            }
        });
    });
    b.add(&row("Steam and gaming tools", if is_live() { "Install Orlithen OS to the disk first, then set this up." } else { "Steam plays Linux games, and many Windows games through Proton." }, &go));
    b.add(&bar);
    b.add(&note);
    for x in [bar.upcast_ref::<gtk::Widget>(), note.upcast_ref()] {
        x.set_no_show_all(true);
    }

    let d = button("Check drivers", false);
    d.connect_clicked(|_| spawn("orlithen-drivers", &[]));
    b.add(&row("Drivers", "The right graphics driver makes the biggest difference.", &d));

    let c = button("Copy", false);
    c.connect_clicked(|c| {
        gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).set_text(LAUNCH);
        c.set_label("Copied");
    });
    b.add(&row("Game mode", &format!("Gives a game more of your processor. In Steam, open the game's Properties and paste this into Launch options:\n{LAUNCH}"), &c));

    b.add(&row("Even mouse movement", "Turns off mouse acceleration, for steadier aim.", &switch("mouse-flat", is("mouse-flat", false), |_| spawn("/usr/lib/orlithen/mouse", &[]))));
    b.add(&row("Show frame rate in games", "Works in games that use Vulkan. Applies the next time you log in.", &switch("mangohud", is("mangohud", false), |_| {})));
    b
}

fn network() -> gtk::Box {
    let b = vbox(10);
    let s = out("nmcli", &["-t", "-f", "DEVICE,TYPE,STATE", "device"]);
    let mut any = false;
    for l in s.lines() {
        let p: Vec<_> = l.split(':').collect();
        if p.len() < 3 || !["ethernet", "wifi"].contains(&p[1]) {
            continue;
        }
        any = true;
        let ip = out("nmcli", &["-t", "-f", "IP4.ADDRESS", "device", "show", p[0]]);
        let ip = ip.split_once(':').map_or("", |x| x.1).split('/').next().unwrap_or("").trim().to_string();
        let up = p[2].starts_with("connected");
        let st = label(if up { "Connected" } else { "Not connected" }, if up { "good" } else { "dim" });
        b.add(&row(if p[1] == "wifi" { "Wi-Fi" } else { "Cable" }, &if ip.is_empty() { p[0].to_string() } else { format!("{} - {ip}", p[0]) }, &st));
    }
    if !any {
        b.add(&label("No network device found.", "dim"));
    }
    let e = button("Edit connections...", false);
    e.set_halign(gtk::Align::Start);
    e.connect_clicked(|_| spawn("nm-connection-editor", &[]));
    b.add(&e);
    b
}

fn keyboard_page() -> gtk::Box {
    let b = vbox(10);
    b.pack_start(
        &picker(keyboards(), &keyboard(), 240, |k| {
            let _ = fs::write(conf("keyboard"), format!("{k}\n"));
            out("/usr/lib/orlithen/keys", &[k]);
        }),
        true,
        true,
        0,
    );
    let t = gtk::Entry::new();
    t.set_placeholder_text(Some("Try your keyboard here"));
    b.add(&t);
    let now = out("setxkbmap", &["-query"]).contains("caps:shiftlock");
    b.add(&row("Caps Lock also types numbers", "Like French keyboards in Windows. It changes how you type passwords here too, but not on the login screen.", &switch("caps-numbers", now, |_| {
        out("/usr/lib/orlithen/keys", &[]);
    })));
    b
}

fn time(win: &gtk::Window) -> gtk::Box {
    let b = vbox(10);
    b.add(&label("Pick the city closest to you.", "dim"));
    let w = win.clone();
    b.pack_start(
        &picker(timezones(), &timezone(), 300, move |z| {
            let w = w.clone();
            stream(&["timedatectl", "set-timezone", z], None, move |m| {
                if matches!(m, Msg::Done(false)) {
                    alert(&w, "The time zone wasn't changed.");
                }
            });
        }),
        true,
        true,
        0,
    );
    b
}

fn account() -> gtk::Box {
    let b = vbox(10);
    let user = glib::user_name().to_string_lossy().into_owned();
    let p = button("Change password...", false);
    p.set_sensitive(!is_live());
    p.connect_clicked(|_| spawn("xfce4-terminal", &["--title=Change password", "-x", "/usr/lib/orlithen/passwd"]));
    b.add(&row(&user, if is_live() { "You're trying Orlithen OS. Install it to get your own account." } else { "Your account on this computer." }, &p));
    b
}

/// Which system the start menu picks by itself.
fn first_system(win: &gtk::Window) -> gtk::Box {
    let c = gtk::ComboBoxText::new();
    c.append(Some("orlithen"), "Orlithen OS");
    c.append(Some("windows"), "Windows");
    let now = || if fs::read_to_string("/etc/default/grub.d/zz-first-system.cfg").unwrap_or_default().contains("\"Windows\"") { "windows" } else { "orlithen" };
    c.set_active_id(Some(now()));
    let w = win.clone();
    c.connect_changed(move |c| {
        let id = c.active_id().unwrap_or_default().to_string();
        if id.is_empty() || id == now() {
            return;
        }
        c.set_sensitive(false);
        let (c, w, said) = (c.clone(), w.clone(), std::cell::RefCell::new(String::new()));
        stream(&["pkexec", "/usr/lib/orlithen/first", &id], None, move |m| match m {
            Msg::Line(l) => *said.borrow_mut() = l,
            Msg::Done(ok) => {
                c.set_sensitive(true);
                if !ok {
                    c.set_active_id(Some(now()));
                    let s = said.borrow();
                    alert(&w, if s.is_empty() { "Cancelled. Nothing was changed." } else { &s });
                }
            }
        });
    });
    row("Start first", "The start menu picks this one after 10 seconds.", &c)
}

fn about(win: &gtk::Window) -> gtk::Box {
    let b = vbox(10);
    let read = |f: &str| fs::read_to_string(f).unwrap_or_default();
    let os = read("/etc/os-release");
    let get = |k: &str| os.lines().find_map(|l| l.strip_prefix(k)).unwrap_or("").trim_matches('"').to_string();
    let top = hbox(16);
    top.add(&icon("orlithen-logo", 72));
    let t = vbox(3);
    t.set_valign(gtk::Align::Center);
    t.add(&label(&get("PRETTY_NAME="), "h1"));
    t.add(&label("An operating system beyond the ordinary.", "dim"));
    top.add(&t);
    b.add(&top);
    let mem = read("/proc/meminfo");
    let kb = |k: &str| mem.lines().find_map(|l| l.strip_prefix(k)).and_then(|l| l.split_whitespace().next()?.parse::<f64>().ok()).unwrap_or(0.0) / 1048576.0;
    let cpu = read("/proc/cpuinfo").lines().find_map(|l| l.strip_prefix("model name")).map(|l| l.trim_start_matches([' ', '\t', ':']).to_string()).unwrap_or_default();
    let df = out("df", &["-h", "--output=avail,size", "/"]);
    let disk = df.lines().nth(1).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" free of ")).unwrap_or_default();
    let g = cls(gtk::Grid::new(), "card");
    g.set_row_spacing(9);
    g.set_column_spacing(28);
    for (i, (k, v)) in [
        ("Processor", cpu),
        ("Memory", format!("{:.1} GB used of {:.1} GB", kb("MemTotal:") - kb("MemAvailable:"), kb("MemTotal:"))),
        ("Disk", if is_live() { "Running without installing".into() } else { disk }),
        ("Linux kernel", read("/proc/sys/kernel/osrelease").trim().into()),
        ("Built from", "Ubuntu 24.04 LTS packages".to_string()),
    ]
    .iter()
    .enumerate()
    {
        g.attach(&label(k, "dim"), 0, i as i32, 1, 1);
        g.attach(&label(v, ""), 1, i as i32, 1, 1);
    }
    b.add(&g);
    if !is_live() && std::path::Path::new("/etc/default/orlithen-windows").exists() {
        b.add(&first_system(win));
    }
    if !is_live() {
        b.add(&row("Tell me about updates", "Looks once a day, and not on limited connections like a phone's hotspot.", &switch("update-news", is("update-news", true), |_| {})));
    }
    let u = button("Check for updates", true);
    u.set_halign(gtk::Align::Start);
    u.connect_clicked(|_| spawn("orlithen-software", &["update"]));
    b.add(&u);
    b
}

#[cfg(test)]
mod tests {
    #[test]
    fn xrandr() {
        let q = "Screen 0: minimum 320 x 200\nDP-0 disconnected (normal)\nDP-2 connected primary 2560x1440+0+0 (normal) 600mm x 340mm\n   2560x1440    143.97*+  120.00    59.95 +\n   1920x1080    119.88    60.00\n   1920x1080i    60.00\nHDMI-0 connected 1920x1080+2560+0\n   1920x1080     75.00*\n";
        let (o, l, now) = super::modes(q);
        assert_eq!(o, "DP-2");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].1, ["143.97", "120.00", "59.95"]);
        assert_eq!(now, Some(("2560x1440".into(), "143.97".into())));
    }
}
