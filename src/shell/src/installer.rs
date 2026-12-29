use crate::util::*;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// One way to install, as offered on the first page.
#[derive(Clone, Debug, PartialEq)]
enum Way {
    /// Everything on the disk goes.
    Erase { disk: String, windows: bool, used: bool },
    /// Uses space no partition covers.
    Free { disk: String, start: u64, bytes: u64 },
    /// Takes space from Windows; the person picks how much.
    Shrink { disk: String, part: String, size: u64, max: u64 },
}

#[derive(Default)]
struct Plan {
    way: Option<Way>,
    title: String,
    share: u64,
    zone: String,
    keys: String,
}

#[derive(Default, Debug)]
struct Found {
    ways: Vec<(Way, String, String)>,
    notes: Vec<(String, String)>,
    small: bool,
}

const GB: u64 = 1_000_000_000;
const NEED: u64 = 10 * GB;
/// The least the installer offers next to another system.
const SHARE: u64 = 20 * GB;

fn gb(b: u64) -> String {
    format!("{} GB", b / GB)
}

/// Turns what /usr/lib/orlithen/disks found into choices, the safest first.
fn read_disks(s: &str) -> Found {
    let mut f = Found::default();
    let (mut shared, mut erase) = (Vec::new(), Vec::new());
    let mut models = std::collections::HashMap::new();
    for l in s.lines() {
        let p: Vec<&str> = l.split('\t').collect();
        let n = |i: usize| p.get(i).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
        match (p[0], p.len()) {
            ("DISK", 6) => {
                let (disk, windows, used) = (p[1].to_string(), p[5] == "windows", p[5] != "empty");
                models.insert(disk.clone(), p[3].to_string());
                if n(2) < NEED {
                    f.small = true;
                    continue;
                }
                let hint = if windows { "Windows is on this disk. Windows and all your files on it will be deleted." } else if used { "There's already something on this disk. Everything on it will be deleted." } else { "This disk is empty." };
                erase.push((Way::Erase { disk: disk.clone(), windows, used }, format!("Erase {} ({}, {disk})", p[3], gb(n(2))), hint.to_string()));
            }
            ("FREE", 4) => {
                let m = models.get(p[1]).cloned().unwrap_or_default();
                shared.push((Way::Free { disk: p[1].into(), start: n(2), bytes: n(3) }, format!("Use the {} of free space on {m}", gb(n(3))), "Keeps everything that's on the disk, including Windows.".to_string()));
            }
            ("SHRINK", 6) => {
                shared.push((Way::Shrink { disk: p[2].into(), part: p[1].into(), size: n(3), max: n(5) }, format!("Share the disk with Windows ({}, {})", p[4], gb(n(3))), "Makes Windows smaller to fit Orlithen OS next to it. Your files stay.".to_string()));
            }
            ("NOTE", 3) => {
                let n = (p[1].to_string(), p[2].to_string());
                if !f.notes.contains(&n) {
                    f.notes.push(n);
                }
            }
            _ => {}
        }
    }
    // Free space first: it changes nothing about Windows at all.
    shared.sort_by_key(|(w, ..)| !matches!(w, Way::Free { .. }));
    f.ways = shared;
    f.ways.extend(erase);
    f
}

/// How big Orlithen OS is by default when it shares: half of what's possible, within reason.
fn default_share(max: u64) -> u64 {
    (max / 2).clamp(SHARE, 200 * GB).min(max)
}

fn way_lines(p: &Plan) -> String {
    match &p.way {
        Some(Way::Erase { disk, .. }) => format!("mode=erase\ndisk={disk}\n"),
        Some(Way::Free { disk, start, bytes }) => format!("mode=free\ndisk={disk}\nstart={start}\nbytes={bytes}\n"),
        Some(Way::Shrink { disk, part, max, .. }) => format!("mode=shrink\ndisk={disk}\npart={part}\nbytes={}\n", p.share.min(*max)),
        None => String::new(),
    }
}

fn login_ok(s: &str) -> bool {
    (1..=31).contains(&s.len()) && s.starts_with(|c: char| c.is_ascii_lowercase()) && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') && !["root", "live", "daemon", "bin", "sys", "sync", "games", "man", "mail", "news", "proxy", "backup", "nobody", "sudo", "audio", "video", "disk", "users", "messagebus", "polkitd", "lightdm", "rtkit", "staff", "adm"].contains(&s)
}

fn host_ok(s: &str) -> bool {
    (1..=63).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !s.starts_with('-') && !s.ends_with('-')
}

fn page(title: &str, hint: &str) -> gtk::Box {
    let b = vbox(14);
    b.set_border_width(32);
    b.add(&label(title, "h1"));
    if !hint.is_empty() {
        b.add(&label(hint, "dim"));
    }
    b
}

fn field(b: &gtk::Box, name: &str, secret: bool) -> gtk::Entry {
    let v = vbox(5);
    v.add(&label(name, "h2"));
    let e = gtk::Entry::new();
    e.set_visibility(!secret);
    e.set_max_length(120);
    v.add(&e);
    b.add(&v);
    e
}

pub fn open() {
    let win = window("Install Orlithen OS", "orlithen-setup", 680, 600);
    if !is_live() {
        alert(&win, "Orlithen OS is already installed on this computer.");
        std::process::exit(0);
    }
    let plan = Rc::new(RefCell::new(Plan { zone: timezone(), keys: keyboard(), ..Default::default() }));
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);

    // 1. Disk
    let p1 = page("How do you want to install?", "");
    let looking = label("Looking at your disks...", "dim");
    p1.add(&looking);
    let choices = vbox(10);
    p1.add(&choices);

    // 2. You
    let p2 = page("About you", "");
    let name = field(&p2, "Your name", false);
    let login = field(&p2, "Login name", false);
    let host = field(&p2, "Computer name", false);
    host.set_text("orlithen");
    let pass = field(&p2, "Password", true);
    let again = field(&p2, "Password again", true);
    let typed = Rc::new(Cell::new(false));
    let (l2, t2, by_us) = (login.clone(), typed.clone(), Rc::new(Cell::new(false)));
    let b2 = by_us.clone();
    name.connect_changed(move |n| {
        if !t2.get() {
            let s: String = n.text().to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).skip_while(|c| c.is_ascii_digit()).take(20).collect();
            b2.set(true);
            l2.set_text(&s);
            b2.set(false);
        }
    });
    login.connect_changed(move |_| {
        if !by_us.get() {
            typed.set(true);
        }
    });

    // 3. Region
    let p3 = page("Where are you?", "");
    let cols = hbox(18);
    cols.set_homogeneous(true);
    let (a, b) = (vbox(8), vbox(8));
    a.add(&label("Time zone", "h2"));
    let pl = plan.clone();
    a.pack_start(&picker(timezones(), &timezone(), 260, move |z| pl.borrow_mut().zone = z.into()), true, true, 0);
    b.add(&label("Keyboard", "h2"));
    let pl = plan.clone();
    b.pack_start(
        &picker(keyboards(), &keyboard(), 260, move |k| {
            out("env", &["ORLITHEN_INSTALLING=1", "/usr/lib/orlithen/keys", k]);
            pl.borrow_mut().keys = k.into();
        }),
        true,
        true,
        0,
    );
    cols.pack_start(&a, true, true, 0);
    cols.pack_start(&b, true, true, 0);
    p3.pack_start(&cols, true, true, 0);

    // 4. Last check
    let p4 = page("Ready to install", "");
    let summary = label("", "");
    let c = cls(vbox(0), "card");
    c.add(&summary);
    p4.add(&c);
    let sure = gtk::CheckButton::new();
    let sure_text = label("", "");
    sure.add(&sure_text);
    let c = cls(vbox(0), "card warn");
    c.add(&sure);
    p4.add(&c);

    // 5. Work
    let p5 = page("Installing Orlithen OS", "This takes a few minutes.");
    let bar = gtk::ProgressBar::new();
    let status = label("Getting ready", "dim");
    p5.add(&bar);
    p5.add(&status);

    for (i, p) in [&p1, &p2, &p3, &p4, &p5].into_iter().enumerate() {
        stack.add_named(&scroll(p), &i.to_string());
    }
    let foot = cls(hbox(8), "foot");
    let msg = label("", "bad");
    let back = button("Back", false);
    let next = button("Next", true);
    foot.pack_start(&msg, true, true, 8);
    foot.add(&back);
    foot.add(&next);
    let all = vbox(0);
    all.pack_start(&stack, true, true, 0);
    all.pack_end(&foot, false, false, 0);
    win.add(&all);
    win.show_all();
    back.set_sensitive(false);
    next.set_sensitive(false);

    let at = Rc::new(Cell::new(0));
    let ready = Rc::new(Cell::new(false));
    let warn = Rc::new(RefCell::new(String::new()));
    {
        let text = RefCell::new(String::new());
        let (choices, plan, next, ready, warn) = (choices.clone(), plan.clone(), next.clone(), ready.clone(), warn.clone());
        stream(&["sudo", "-n", "/usr/lib/orlithen/disks"], None, move |m| match m {
            Msg::Line(l) => {
                let mut t = text.borrow_mut();
                t.push_str(&l);
                t.push('\n');
            }
            Msg::Done(_) => {
                looking.hide();
                show_ways(&choices, read_disks(&text.borrow()), &plan, &next, &ready, &warn);
            }
        });
    }
    let running = Rc::new(Cell::new(false));
    let r = running.clone();
    win.connect_delete_event(move |w, _| {
        if r.get() {
            alert(w, "Orlithen OS is being installed. Please wait until it's done.");
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });

    let n2 = next.clone();
    sure.connect_toggled(move |s| n2.set_sensitive(s.is_active()));

    let go = {
        let (stack, back, next, at, sure, msg) = (stack.clone(), back.clone(), next.clone(), at.clone(), sure.clone(), msg.clone());
        let (plan, ready) = (plan.clone(), ready.clone());
        move |i: i32| {
            at.set(i);
            stack.set_visible_child_name(&i.to_string());
            back.set_sensitive(i > 0 && i < 4);
            let erase = matches!(plan.borrow().way, Some(Way::Erase { .. }));
            next.set_label(match (i, erase) {
                (3, true) => "Erase disk and install",
                (3, false) => "Install next to Windows",
                _ => "Next",
            });
            msg.set_text("");
            if i == 3 {
                sure.set_active(false);
                next.set_sensitive(false);
            } else {
                next.set_sensitive(i != 0 || ready.get());
            }
        }
    };
    let (g, a2) = (go.clone(), at.clone());
    back.connect_clicked(move |_| g(a2.get() - 1));

    let (pass2, name2) = (pass.clone(), name.clone());
    let done = Rc::new(Cell::new(false));
    next.connect_clicked(move |next| {
        if done.get() {
            spawn("systemctl", &["reboot"]);
            return;
        }
        match at.get() {
            1 => {
                let problem = if name2.text().trim().is_empty() || name2.text().contains([':', ',', '=']) {
                    "Type your name (without : , or =)."
                } else if !login_ok(&login.text()) {
                    "The login name needs small letters and numbers, starting with a letter."
                } else if !host_ok(&host.text()) {
                    "The computer name can only have letters, numbers and dashes."
                } else if pass2.text().chars().count() < 6 {
                    "Use a password of at least 6 characters."
                } else if pass2.text() != again.text() {
                    "The two passwords aren't the same."
                } else {
                    ""
                };
                msg.set_text(problem);
                if problem.is_empty() {
                    go(2);
                }
            }
            2 => {
                go(3);
                let p = plan.borrow();
                let place = match &p.way {
                    Some(Way::Shrink { size, .. }) => format!("Next to Windows. Orlithen OS gets {}, Windows keeps {}.", gb(p.share), gb(size.saturating_sub(p.share))),
                    _ => p.title.clone(),
                };
                summary.set_text(&format!("{place}\n\nName:  {} ({})\nComputer:  {}\nTime zone:  {}\nKeyboard:  {}", name2.text(), login.text(), host.text(), p.zone.replace('_', " "), p.keys));
                sure_text.set_text(&match &p.way {
                    Some(Way::Erase { disk, windows: true, .. }) => format!("Delete Windows and everything else on {disk}. This can't be undone."),
                    Some(Way::Erase { disk, .. }) => format!("Erase everything on {disk}"),
                    _ => {
                        let w = warn.borrow();
                        format!("My important files are backed up somewhere else, and the PC is plugged in.{}{w}", if w.is_empty() { "" } else { "\n\n" })
                    }
                });
            }
            3 => {
                go(4);
                foot.hide();
                running.set(true);
                let p = plan.borrow();
                let input = way_lines(&p) + &format!("name={}\nuser={}\nhost={}\nzone={}\nkeys={}\npass={}\n", name2.text().trim(), login.text(), host.text(), p.zone, p.keys, pass2.text());
                let (bar, status, foot, next, back, msg, running, done, stack) = (bar.clone(), status.clone(), foot.clone(), next.clone(), back.clone(), msg.clone(), running.clone(), done.clone(), stack.clone());
                let shared = !matches!(p.way, Some(Way::Erase { .. }));
                let err = RefCell::new(String::new());
                stream(&["sudo", "-n", "/usr/lib/orlithen/install"], Some(input), move |m| match m {
                    Msg::Line(l) => {
                        if let Some((p, t)) = l.strip_prefix("PROGRESS ").and_then(|x| x.split_once(' ')) {
                            bar.set_fraction(p.parse::<f64>().unwrap_or(0.0) / 100.0);
                            status.set_text(t);
                        } else if let Some(e) = l.strip_prefix("ERROR ") {
                            *err.borrow_mut() = e.into();
                        }
                    }
                    Msg::Done(ok) => {
                        running.set(false);
                        foot.show();
                        if ok {
                            done.set(true);
                            bar.set_fraction(1.0);
                            status.set_text(if shared {
                                "Orlithen OS is installed next to Windows. Restart, take out the USB stick, and choose which one to start. The first time you start Windows, it may check its disk. That's normal, so let it finish."
                            } else {
                                "Orlithen OS is installed. Restart to start using it, and take out the USB stick. In VirtualBox, remove the ISO from the machine's optical drive."
                            });
                            back.hide();
                            next.set_label("Restart now");
                            next.set_sensitive(true);
                        } else {
                            next.set_sensitive(false);
                            back.hide();
                            let e = err.borrow();
                            status.set_text(&format!("The installation stopped: {}\nDetails are in /var/log/orlithen-install.log", if e.is_empty() { "something went wrong." } else { &e }));
                            msg.set_text("Not installed");
                            let _ = &stack;
                        }
                    }
                });
            }
            i => go(i + 1),
        }
    });
}

fn show_ways(b: &gtk::Box, f: Found, plan: &Rc<RefCell<Plan>>, next: &gtk::Button, ready: &Rc<Cell<bool>>, warn: &Rc<RefCell<String>>) {
    if let Some((_, t)) = f.notes.iter().find(|n| n.0 == "recovery-key") {
        *warn.borrow_mut() = t.clone();
    }
    // With free space to use, why Windows can't be shrunk no longer matters.
    // A sleeping Windows always does: it should be shut down properly first.
    let has_free = f.ways.iter().any(|(w, ..)| matches!(w, Way::Free { .. }));
    // Never start out on a choice that deletes something.
    let none = gtk::RadioButton::new();
    let safe = f.ways.iter().position(|(w, ..)| !matches!(w, Way::Erase { used: true, .. }));
    let mut pick = None;
    for (i, (way, title, hint)) in f.ways.into_iter().enumerate() {
        let danger = matches!(way, Way::Erase { used: true, .. });
        let c = cls(vbox(6), if danger { "card warn" } else { "card" });
        let r = gtk::RadioButton::from_widget(&none);
        r.add(&label(&title, "h2"));
        c.add(&r);
        let h = label(&hint, if danger { "bad" } else { "dim" });
        h.set_margin_start(26);
        c.add(&h);
        let extra = vbox(4);
        extra.set_margin_start(26);
        extra.set_no_show_all(true);
        if let Way::Shrink { size, max, .. } = way {
            let text = label("", "");
            let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, (SHARE / GB) as f64, (max / GB) as f64, 1.0);
            s.set_draw_value(false);
            let (t, pl) = (text.clone(), plan.clone());
            let update = move |v: f64| {
                let share = (v as u64 * GB).min(max);
                pl.borrow_mut().share = share;
                t.set_text(&format!("Orlithen OS: {}     Windows: {}", gb(share), gb(size - share)));
            };
            let start = (default_share(max) / GB) as f64;
            s.set_value(start);
            update(start);
            s.connect_value_changed(move |s| update(s.value()));
            text.show();
            s.show();
            extra.add(&text);
            extra.add(&s);
        }
        c.add(&extra);
        let (pl, nx, rd) = (plan.clone(), next.clone(), ready.clone());
        r.connect_toggled(move |r| {
            extra.set_visible(r.is_active() && matches!(way, Way::Shrink { .. }));
            if r.is_active() {
                let mut p = pl.borrow_mut();
                p.way = Some(way.clone());
                p.title = title.clone();
                rd.set(true);
                nx.set_sensitive(true);
            }
        });
        if Some(i) == safe {
            pick = Some(r.clone());
        }
        b.add(&c);
    }
    for (code, t) in &f.notes {
        if code != "recovery-key" && (!has_free || code == "sleeping") {
            let c = cls(vbox(4), "card");
            c.add(&label("Installing next to Windows", "h2"));
            c.add(&label(t, "dim"));
            b.add(&c);
        }
    }
    if f.small {
        b.add(&label("Disks smaller than 10 GB aren't shown.", "dim"));
    }
    if b.children().is_empty() {
        b.add(&label("I can't find a disk to install to. In VirtualBox, add a virtual hard disk of 10 GB or more to this machine.", "bad"));
    }
    b.show_all();
    if let Some(r) = pick {
        r.set_active(true);
    }
}

/// The first thing people see when they start from the ISO.
pub fn welcome() {
    let win = window("Welcome", "orlithen-logo", 560, 300);
    win.set_resizable(false);
    let b = vbox(12);
    b.set_border_width(34);
    b.add(&icon("orlithen-logo", 84));
    for (t, c) in [("Welcome to Orlithen OS", "h1"), ("Try it as long as you like. Nothing on this computer changes until you install it.", "dim")] {
        let l = label(t, c);
        l.set_xalign(0.5);
        l.set_justify(gtk::Justification::Center);
        l.set_max_width_chars(44);
        b.add(&l);
    }
    let r = hbox(12);
    r.set_halign(gtk::Align::Center);
    r.set_margin_top(14);
    let (a, i) = (button("Try it first", false), button("Install Orlithen OS", true));
    let w = win.clone();
    a.connect_clicked(move |_| w.close());
    let w = win.clone();
    i.connect_clicked(move |_| {
        spawn("orlithen-setup", &[]);
        w.close();
    });
    r.add(&a);
    r.add(&i);
    b.add(&r);
    win.add(&b);
    win.show_all();
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOWS: &str = "MACHINE\tuefi\nDISK\t/dev/nvme0n1\t1000204886016\tSamsung 980\tgpt\twindows\nFREE\t/dev/nvme0n1\t1465149440\t250000000000\nSHRINK\t/dev/nvme0n1p3\t/dev/nvme0n1\t700000000000\tWindows\t400000000000\nDISK\t/dev/sda\t2000398934016\tWDC\tnone\tempty\nDISK\t/dev/sdb\t8000000000\tStick\tdos\tused\n";

    #[test]
    fn safest_choices_come_first() {
        let f = read_disks(WINDOWS);
        assert!(f.small);
        assert!(matches!(f.ways[0].0, Way::Free { start: 1465149440, bytes: 250000000000, .. }));
        assert!(matches!(f.ways[1].0, Way::Shrink { max: 400000000000, .. }));
        assert!(matches!(f.ways[2].0, Way::Erase { windows: true, .. }));
        assert!(matches!(f.ways[3].0, Way::Erase { windows: false, used: false, .. }));
        assert_eq!(f.ways.len(), 4);
    }

    #[test]
    fn only_windows_is_never_preselected() {
        let f = read_disks("MACHINE\tbios\nDISK\t/dev/sda\t500000000000\tDisk\tdos\twindows\nNOTE\tbios\tWhy\nNOTE\tbios\tWhy\n");
        assert!(f.ways.iter().all(|(w, ..)| matches!(w, Way::Erase { windows: true, .. })));
        assert_eq!(f.notes.len(), 1);
    }

    #[test]
    fn shares() {
        assert_eq!(default_share(400 * GB), 200 * GB);
        assert_eq!(default_share(25 * GB), 20 * GB);
        assert_eq!(default_share(100 * GB), 50 * GB);
        let p = Plan { way: Some(Way::Shrink { disk: "/dev/sda".into(), part: "/dev/sda3".into(), size: 90 * GB, max: 40 * GB }), share: 50 * GB, ..Default::default() };
        assert_eq!(way_lines(&p), "mode=shrink\ndisk=/dev/sda\npart=/dev/sda3\nbytes=40000000000\n");
    }
}
