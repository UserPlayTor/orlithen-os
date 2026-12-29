use crate::util::*;
use gtk::prelude::*;

/// The small panel at the bottom right: sound, network and power.
pub fn open() {
    let win = popup(330, 226, true);
    let b = vbox(12);
    b.set_border_width(16);
    b.add(&volume_row("@DEFAULT_AUDIO_SINK@", "audio-volume-high-symbolic", "audio-volume-muted-symbolic"));

    let net = out("nmcli", &["-t", "-f", "NAME,TYPE", "connection", "show", "--active"]);
    let name = net.lines().find(|l| !l.ends_with(":loopback")).and_then(|l| l.rsplit_once(':')).map(|(n, _)| n.replace("\\:", ":"));
    let n = hbox(10);
    n.set_margin_start(9);
    n.add(&icon(if name.is_some() { "network-wired-symbolic" } else { "network-offline-symbolic" }, 20));
    n.pack_start(&label(&name.map_or("Not connected".into(), |n| format!("Connected: {n}")), ""), true, true, 0);
    b.add(&n);

    let grid = gtk::Grid::new();
    grid.set_column_homogeneous(true);
    grid.set_row_spacing(4);
    grid.set_column_spacing(4);
    let items: [(&str, &str, &str, &[&str]); 4] = [
        ("Settings", "emblem-system-symbolic", "orlithen-settings", &[]),
        ("Log out", "system-log-out-symbolic", "/usr/lib/orlithen/power", &["logout"]),
        ("Restart", "system-reboot-symbolic", "/usr/lib/orlithen/power", &["restart"]),
        ("Shut down", "system-shutdown-symbolic", "/usr/lib/orlithen/power", &["off"]),
    ];
    for (i, (t, ic, cmd, args)) in items.into_iter().enumerate() {
        let a = cls(gtk::Button::new(), "app");
        let h = hbox(10);
        h.add(&icon(ic, 18));
        h.add(&label(t, ""));
        a.add(&h);
        let w = win.clone();
        a.connect_clicked(move |_| {
            spawn(cmd, args);
            w.close();
        });
        grid.attach(&a, i as i32 % 2, i as i32 / 2, 1, 1);
    }
    b.pack_end(&grid, false, false, 0);
    win.add(&b);
    win.show_all();
    win.present();
}
