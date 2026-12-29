//! Looks at the hardware, says what works, and installs what's missing.
//!
//! The kernel already knows which driver runs each device (sysfs), so the scan
//! needs no administrator rights, no internet and takes a few milliseconds.
//! Which NVIDIA or Broadcom package fits is Ubuntu's own detection to decide.

use crate::{apt, candidate, geteuid, guard, installed_version, out, plan, refresh, root, Ctx, Res};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// Something can be installed to make it work, or work better.
    Need,
    /// Nothing drives it, and we know of nothing that would.
    Unknown,
    Works,
}

#[derive(Debug, Clone)]
pub struct Device {
    pub state: State,
    pub kind: &'static str,
    pub name: String,
    pub note: String,
    /// Which bundle fixes it (see `packages`), empty when nothing does.
    pub fix: &'static str,
}

fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p).unwrap_or_default().trim().to_string()
}

fn dirs(p: PathBuf) -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    v
}

fn driver(dev: &Path) -> String {
    fs::read_link(dev.join("driver")).ok().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned())).unwrap_or_default()
}

fn hex(p: PathBuf) -> u32 {
    u32::from_str_radix(read(p).trim_start_matches("0x"), 16).unwrap_or(0)
}

/// "NVIDIA Corporation" + "AD104 [GeForce RTX 4070]" -> "NVIDIA GeForce RTX 4070"
fn pci_name(ids: &str, vendor: u32, device: u32) -> Option<String> {
    let v = format!("{vendor:04x}  ");
    let d = format!("\t{device:04x}  ");
    let mut lines = ids.lines().skip_while(|l| !l.starts_with(&v));
    let maker = lines.next()?[6..].to_string();
    let maker = match vendor {
        0x10de => "NVIDIA".into(),
        0x1002 => "AMD".into(),
        0x8086 => "Intel".into(),
        0x14e4 => "Broadcom".into(),
        0x10ec => "Realtek".into(),
        _ => maker.split(['[', ',']).next().unwrap_or("").trim().trim_end_matches(" Corporation").trim_end_matches(" Inc.").to_string(),
    };
    let model = lines.take_while(|l| l.starts_with('\t') || l.starts_with('#')).find_map(|l| l.strip_prefix(&d));
    Some(match model {
        // Graphics cards carry the name people know in brackets.
        Some(m) => match m.split_once('[').and_then(|(_, r)| r.rsplit_once(']')) {
            Some((nice, _)) if [0x10de, 0x1002].contains(&vendor) => format!("{maker} {nice}"),
            _ => format!("{maker} {m}"),
        },
        None => format!("{maker} device {device:04x}"),
    })
}

pub struct Has<'a> {
    pub installed: &'a dyn Fn(&str) -> bool,
    /// Firmware files the kernel asked for and didn't find.
    pub missing: Vec<String>,
}

/// Which firmware bundle holds a file the kernel couldn't find.
fn firmware_fix(missing: &[String], drv: &str) -> Option<&'static str> {
    let hit = |words: &[&str]| missing.iter().any(|m| words.iter().any(|w| m.starts_with(w)));
    let (words, fix): (&[&str], _) = match drv {
        d if d.starts_with("ath") => (&["ath"], "firmware-qualcomm"),
        d if d.starts_with("iwl") => (&["iwlwifi", "intel/iwlwifi"], "firmware-all"),
        d if d.starts_with("rtw") || d.starts_with("rtl") || d == "r8169" => (&["rtw", "rtl"], "firmware-all"),
        d if d.starts_with("mt7") => (&["mediatek", "mt7"], "firmware-all"),
        "amdgpu" => (&["amdgpu"], "firmware-all"),
        "i915" | "xe" => (&["i915", "xe"], "firmware-all"),
        "mwifiex_pcie" => (&["mrvl"], "firmware-all"),
        "brcmfmac" | "b43" => (&["brcm", "b43"], "firmware-all"),
        _ => return None,
    };
    hit(words).then_some(fix)
}

pub fn scan(sys: &Path, ids: &str, has: &Has) -> Vec<Device> {
    let mut found = Vec::new();
    for d in dirs(sys.join("bus/pci/devices")) {
        let class = hex(d.join("class")) >> 8;
        let (kind, what) = match class {
            0x0300 | 0x0302 | 0x0380 => ("display", "graphics"),
            0x0280 | 0x0d11 | 0x0d80 => ("wifi", "Wi-Fi"),
            0x0200 => ("network", "network"),
            0x0401 | 0x0403 | 0x0480 => ("sound", "sound"),
            0x0106 | 0x0108 | 0x0104 | 0x0101 => ("disk", "storage"),
            _ => continue,
        };
        let (vendor, device) = (hex(d.join("vendor")), hex(d.join("device")));
        let name = pci_name(ids, vendor, device).unwrap_or_else(|| format!("Unknown {what} device ({vendor:04x}:{device:04x})"));
        let drv = driver(&d);
        let (state, note, fix) = if vendor == 0x10de && kind == "display" && drv != "nvidia" {
            if (has.installed)("nvidia") || has.missing.iter().any(|m| m == "nvidia-too-old") {
                // Either waiting for a restart, or checked before and too old for NVIDIA's driver.
                if has.missing.iter().any(|m| m == "nvidia-too-old") {
                    (State::Works, "This card is too old for NVIDIA's current driver, so it uses the open one".into(), "")
                } else {
                    (State::Works, "NVIDIA's driver is installed. Restart to start using it".into(), "")
                }
            } else {
                (State::Need, "Games need NVIDIA's own driver".into(), "nvidia")
            }
        } else if let Some(f) = firmware_fix(&has.missing, &drv) {
            (State::Need, "Its firmware is missing".into(), f)
        } else if !drv.is_empty() {
            (State::Works, format!("Working ({drv})"), "")
        } else if vendor == 0x14e4 && kind == "wifi" {
            (State::Need, "Needs Broadcom's own driver".into(), "broadcom")
        } else {
            (State::Unknown, "No driver found for this device yet".into(), "")
        };
        found.push(Device { state, kind, name, note, fix });
    }
    for d in dirs(sys.join("bus/usb/devices")) {
        // Interfaces are listed as "1-2:1.0"; devices have no colon.
        let id = d.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if id.contains(':') || id.starts_with("usb") || hex(d.join("bDeviceClass")) == 9 {
            continue;
        }
        let parts: Vec<(u32, u32, String)> = dirs(d.clone())
            .into_iter()
            .filter(|i| i.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{id}:"))))
            .map(|i| (hex(i.join("bInterfaceClass")), hex(i.join("bInterfaceSubClass")), driver(&i)))
            .collect();
        if parts.is_empty() {
            continue;
        }
        let is = |c: u32| parts.iter().any(|p| p.0 == c);
        let drv = parts.iter().map(|p| p.2.as_str()).find(|d| !d.is_empty()).unwrap_or("").to_string();
        let product = read(d.join("product"));
        let maker = read(d.join("manufacturer"));
        let mut name = if product.is_empty() { format!("USB device {}:{}", read(d.join("idVendor")), read(d.join("idProduct"))) } else { product.clone() };
        if !maker.is_empty() && !product.is_empty() && !product.to_lowercase().starts_with(&maker.to_lowercase()) {
            name = format!("{maker} {product}");
        }
        if product.is_empty() && parts.iter().any(|p| p.0 == 0xe0 && p.1 == 1) {
            name = "Bluetooth adapter".into();
        }
        let low = name.to_lowercase();
        let pad = ["xpad", "playstation", "nintendo", "xone"].iter().any(|d| drv.contains(d)) || ["controller", "gamepad", "joystick", "dualsense", "dualshock"].iter().any(|w| low.contains(w)) && is(3);
        let (kind, need, note) = if is(7) {
            ("printer", if (has.installed)("cups") { "" } else { "printing" }, "Printing isn't set up yet")
        } else if parts.iter().any(|p| p.0 == 0xe0 && p.1 == 1) {
            ("bluetooth", if (has.installed)("bluez") { "" } else { "bluetooth" }, "Bluetooth isn't set up yet")
        } else if pad {
            ("gamepad", "", "")
        } else if is(0x0e) {
            ("camera", "", "")
        } else if is(1) {
            ("sound", "", "")
        } else if is(8) {
            ("disk", "", "")
        } else if is(3) {
            ("input", "", "")
        } else if ["mt7", "rtw", "rtl8", "r8", "ath", "carl"].iter().any(|w| drv.starts_with(w)) {
            ("wifi", "", "")
        } else {
            ("usb", "", "")
        };
        let (state, note, fix) = if !need.is_empty() {
            (State::Need, note.to_string(), need)
        } else if let Some(f) = firmware_fix(&has.missing, &drv) {
            (State::Need, "Its firmware is missing".into(), f)
        } else if drv.is_empty() && !["printer", "bluetooth"].contains(&kind) {
            (State::Unknown, "No driver found for this device yet".into(), "")
        } else {
            (State::Works, if drv.is_empty() { "Working".into() } else { format!("Working ({drv})") }, "")
        };
        found.push(Device { state, kind, name, note, fix });
    }
    found.sort_by_key(|d| d.state);
    found
}

const TOO_OLD: &str = "/var/lib/orl/nvidia-too-old";

fn missing_firmware() -> Vec<String> {
    let log = out("journalctl", &["-k", "-b", "-q", "--no-pager", "-o", "cat"]).unwrap_or_default();
    let mut v = parse_missing(&log);
    if fs::metadata(TOO_OLD).is_ok() {
        v.push("nvidia-too-old".into());
    }
    v
}

/// The kernel often tries several versions of a file, newest first, and is happy
/// with an older one. Only a device that gave up counts, which it says in words.
fn parse_missing(log: &str) -> Vec<String> {
    let gave_up = |file: &str| {
        let family = file.split(['/', '-', '_']).next().unwrap_or(file);
        log.lines().any(|l| {
            let l = l.to_lowercase();
            l.contains(family) && (l.contains("no suitable firmware") || l.contains("fatal error during gpu init") || l.contains("could not init firmware") || l.contains("failed to load firmware") || l.contains("could not probe fw") || l.contains("could not fetch firmware") || l.contains("minimum version required"))
        })
    };
    log.lines()
        .filter_map(|l| l.split("Direct firmware load for ").nth(1)?.split(' ').next())
        .filter(|f| gave_up(f))
        .map(String::from)
        .collect()
}

fn is_installed(p: &str) -> bool {
    if p == "nvidia" {
        // The driver's version is part of its package name.
        return !nvidia_drivers().is_empty();
    }
    installed_version(p).is_some()
}

fn nvidia_drivers() -> Vec<String> {
    let s = out("dpkg-query", &["-W", "-f=${db:Status-Abbrev}|${Package}\n", "nvidia-driver-*"]).unwrap_or_default();
    s.lines().filter_map(|l| l.strip_prefix("ii |")).map(String::from).collect()
}

pub fn devices() -> Vec<Device> {
    let ids = fs::read_to_string("/usr/share/misc/pci.ids").unwrap_or_default();
    scan(Path::new("/sys"), &ids, &Has { installed: &is_installed, missing: missing_firmware() })
}

pub fn list(c: &Ctx) -> Res {
    let all = devices();
    if c.machine {
        for d in &all {
            let s = match d.state {
                State::Need => "need",
                State::Unknown => "unknown",
                State::Works => "works",
            };
            println!("DEV {s}\t{}\t{}\t{}\t{}", d.kind, d.name, d.note, d.fix);
        }
        return Ok(());
    }
    for d in &all {
        let mark = match d.state {
            State::Need => c.paint("38;5;221", "!"),
            State::Unknown => c.dim("?"),
            State::Works => c.paint("38;5;115", "+"),
        };
        println!("{mark} {}\n  {}", c.bold(&d.name), c.dim(&d.note));
    }
    println!();
    if all.iter().any(|d| d.state == State::Need) {
        println!("Install what's missing with: {}", c.accent("orl drivers install"));
    } else {
        println!("Everything that needs a driver has one.");
    }
    Ok(())
}

/// Picks package names out of `ubuntu-drivers list`, whose format has varied:
/// "nvidia-driver-580 linux-modules-nvidia-580-generic" or one per line with notes.
fn parse_recommended(s: &str) -> Vec<String> {
    s.split_whitespace()
        .map(|w| w.trim_matches([',', '(', ')']))
        .filter(|w| ["nvidia-driver-", "linux-modules-nvidia-", "broadcom-", "bcmwl-", "firmware-"].iter().any(|p| w.starts_with(p)))
        .map(String::from)
        .collect()
}

fn packages(c: &Ctx, fix: &str) -> Res<Vec<String>> {
    let fixed = |v: &[&str]| Ok(v.iter().map(|s| s.to_string()).collect());
    match fix {
        "nvidia" | "broadcom" => {
            let all = parse_recommended(&out("ubuntu-drivers", &["list", "--recommended"]).unwrap_or_default());
            let mut v: Vec<String> = all.into_iter().filter(|p| p.contains("nvidia") == (fix == "nvidia")).collect();
            if v.iter().any(|p| p.ends_with("-dkms") || p.ends_with("-source")) {
                // This kind is built on this computer, which needs the kernel's headers.
                v.push("linux-headers-generic-hwe-24.04".into());
            }
            if fix == "nvidia" {
                if v.is_empty() {
                    let _ = fs::create_dir_all("/var/lib/orl");
                    let _ = fs::write(TOO_OLD, "");
                    c.say("Your NVIDIA card is too old for NVIDIA's current driver, so it keeps using the open one.");
                }
                v.extend(nvidia_32(&v));
            }
            Ok(v)
        }
        "printing" => fixed(&["cups", "cups-client", "cups-filters", "ipp-usb", "printer-driver-all", "system-config-printer"]),
        "bluetooth" => fixed(&["bluez", "blueman", "libspa-0.2-bluetooth"]),
        "firmware-qualcomm" => fixed(&["linux-firmware-qualcomm-wireless"]),
        "firmware-all" => fixed(&["linux-firmware"]),
        _ => Err(format!("I don't know how to install \"{fix}\".")),
    }
}

/// Steam and many games are 32-bit, and need the matching 32-bit half of the driver.
fn nvidia_32(v: &[String]) -> Option<String> {
    if !has_i386() {
        return None;
    }
    let ver = v.iter().find_map(|p| p.strip_prefix("nvidia-driver-"))?.trim_end_matches("-open").to_string();
    Some(format!("libnvidia-gl-{ver}:i386"))
}

fn has_i386() -> bool {
    out("dpkg", &["--print-foreign-architectures"]).is_some_and(|s| s.contains("i386"))
}

pub fn install(c: &Ctx) -> Res {
    if live() {
        return Err("Drivers can only be added after you install Orlithen OS to the disk, because they need a restart to work.".into());
    }
    root()?;
    let fixes: BTreeSet<&str> = devices().iter().filter(|d| d.state == State::Need).map(|d| d.fix).collect();
    if fixes.is_empty() {
        c.say("Everything that needs a driver has one.");
        return Ok(());
    }
    c.say("Refreshing the app list...");
    refresh(c)?;
    let mut want = Vec::new();
    for f in &fixes {
        want.extend(packages(c, f)?);
    }
    add(c, want, "Installing drivers")?;
    if fixes.contains("printing") || fixes.contains("bluetooth") {
        c.say("Done. Restart to finish setting up your devices.");
    } else {
        c.say("Done. Restart to start using the new drivers.");
    }
    Ok(())
}

fn live() -> bool {
    fs::metadata("/run/orlithen-live").is_ok()
}

fn add(c: &Ctx, mut want: Vec<String>, title: &str) -> Res {
    want.sort();
    want.dedup();
    want.retain(|p| installed_version(p).is_none());
    if want.is_empty() {
        return Ok(());
    }
    if let Some(p) = want.iter().find(|p| candidate(p).is_none()) {
        return Err(format!("The package {p} isn't available right now. Try again later."));
    }
    let mut a = vec!["install"];
    a.extend(want.iter().map(String::as_str));
    let (inst, removed) = plan(&a)?;
    guard(&removed)?;
    c.say(&format!("{title} ({} packages)", inst.len()));
    if !c.machine {
        c.say(&c.dim(&want.join(" ")));
    }
    if !c.ask("Continue?") {
        return Err("Nothing was changed.".into());
    }
    apt(c, &a, 0.0, 100.0)
}

// ---------------------------------------------------------------- gaming

const GAMING: &[&str] = &[
    "steam-installer", "steam-devices", "gamemode", "libgamemode0", "libgamemodeauto0", "mangohud", "mesa-vulkan-drivers", "mesa-vulkan-drivers:i386",
    "libgl1-mesa-dri:i386", "libgl1:i386", "libgamemode0:i386", "libgamemodeauto0:i386",
];

pub fn gaming(c: &Ctx) -> Res {
    if live() {
        return Err("Install Orlithen OS to the disk first. Steam and games need room, and nothing is kept in the trial.".into());
    }
    // SAFETY: geteuid has no preconditions.
    let who = if unsafe { geteuid() } == 0 { std::env::var("SUDO_USER").ok().or_else(pkexec_user) } else { None };
    root()?;
    if !has_i386() {
        c.say("Turning on 32-bit support, which Steam needs...");
        out("dpkg", &["--add-architecture", "i386"]).ok_or("Couldn't turn on 32-bit support.")?;
    }
    c.say("Refreshing the app list...");
    refresh(c)?;
    let mut want: Vec<String> = GAMING.iter().map(|s| s.to_string()).collect();
    // An NVIDIA driver that's already there needs its 32-bit half too.
    want.extend(nvidia_32(&nvidia_drivers()));
    add(c, want, "Setting up gaming")?;
    if let Some(u) = who {
        let _ = out("groupadd", &["-rf", "gamemode"]);
        let _ = out("usermod", &["-aG", "gamemode", &u]);
    }
    c.say("Done. Restart once, then open Steam from the app menu.");
    Ok(())
}

fn pkexec_user() -> Option<String> {
    let uid = std::env::var("PKEXEC_UID").ok()?;
    let s = out("getent", &["passwd", &uid])?;
    s.split(':').next().map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    struct Fake(PathBuf);
    impl Fake {
        fn new(n: &str) -> Self {
            let p = std::env::temp_dir().join(format!("orl-test-{n}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(p.join("drv")).unwrap();
            Fake(p)
        }
        fn put(&self, dir: &str, files: &[(&str, &str)], drv: &str) {
            let d = self.0.join(dir);
            fs::create_dir_all(&d).unwrap();
            for (f, v) in files {
                fs::write(d.join(f), format!("{v}\n")).unwrap();
            }
            if !drv.is_empty() {
                symlink(self.0.join("drv").join(drv), d.join("driver")).unwrap();
            }
        }
        fn pci(&self, n: &str, class: &str, v: &str, d: &str, drv: &str) {
            self.put(&format!("bus/pci/devices/{n}"), &[("class", class), ("vendor", v), ("device", d)], drv);
        }
        fn scan(&self, have: &[&str], missing: &[&str]) -> Vec<Device> {
            let ids = "10de  NVIDIA Corporation\n\t2786  AD104 [GeForce RTX 4070]\n\t\t1462 5134  X\n14e4  Broadcom Inc. and subsidiaries\n\t43a0  BCM4360 802.11ac Wireless\n168c  Qualcomm Atheros\n\t003e  QCA6174\n";
            scan(&self.0, ids, &Has { installed: &|p| have.contains(&p), missing: missing.iter().map(|s| s.to_string()).collect() })
        }
    }
    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn nvidia_card() {
        let f = Fake::new("nv");
        f.pci("0000:01:00.0", "0x030000", "0x10de", "0x2786", "nouveau");
        f.pci("0000:00:1f.0", "0x060100", "0x8086", "0x1234", "");
        let r = f.scan(&[], &[]);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].state, r[0].fix, r[0].name.as_str()), (State::Need, "nvidia", "NVIDIA GeForce RTX 4070"));
        assert_eq!(f.scan(&["nvidia"], &[])[0].state, State::Works);
        assert_eq!(f.scan(&[], &["nvidia-too-old"])[0].state, State::Works);
    }

    #[test]
    fn nvidia_card_with_its_driver_works() {
        let f = Fake::new("nv2");
        f.pci("0000:01:00.0", "0x030000", "0x10de", "0x2786", "nvidia");
        assert_eq!(f.scan(&[], &[])[0].state, State::Works);
    }

    #[test]
    fn wifi() {
        let f = Fake::new("wifi");
        f.pci("0000:02:00.0", "0x028000", "0x14e4", "0x43a0", "");
        f.pci("0000:03:00.0", "0x028000", "0x168c", "0x003e", "ath10k_pci");
        let r = f.scan(&[], &["ath10k/QCA6174/hw3.0/firmware-6.bin"]);
        assert_eq!(r.iter().map(|d| d.fix).collect::<Vec<_>>(), ["broadcom", "firmware-qualcomm"]);
        assert_eq!(f.scan(&[], &[])[1].state, State::Works);
    }

    #[test]
    fn usb() {
        let f = Fake::new("usb");
        f.put("bus/usb/devices/usb1", &[("bDeviceClass", "09")], "");
        f.put("bus/usb/devices/1-1", &[("bDeviceClass", "00"), ("product", "DeskJet 2700"), ("manufacturer", "HP")], "");
        f.put("bus/usb/devices/1-1/1-1:1.0", &[("bInterfaceClass", "07"), ("bInterfaceSubClass", "01")], "");
        f.put("bus/usb/devices/1-2", &[("bDeviceClass", "ff"), ("product", "Xbox Controller"), ("manufacturer", "Microsoft")], "");
        f.put("bus/usb/devices/1-2/1-2:1.0", &[("bInterfaceClass", "ff"), ("bInterfaceSubClass", "5d")], "xpad");
        f.put("bus/usb/devices/1-3", &[("bDeviceClass", "e0")], "");
        f.put("bus/usb/devices/1-3/1-3:1.0", &[("bInterfaceClass", "e0"), ("bInterfaceSubClass", "01")], "btusb");
        let r = f.scan(&[], &[]);
        let get = |k: &str| r.iter().find(|d| d.kind == k).unwrap();
        assert_eq!(r.len(), 3);
        assert_eq!((get("printer").fix, get("printer").name.as_str()), ("printing", "HP DeskJet 2700"));
        assert_eq!(get("gamepad").state, State::Works);
        assert_eq!(get("bluetooth").fix, "bluetooth");
        assert!(f.scan(&["cups", "bluez"], &[]).iter().all(|d| d.state == State::Works));
    }

    #[test]
    fn a_newer_firmware_that_is_missing_is_normal() {
        let ok = "iwlwifi 0000:00:14.3: Direct firmware load for iwlwifi-so-a0-gf-a0-90.ucode failed with error -2\niwlwifi 0000:00:14.3: loaded firmware version 89";
        assert!(parse_missing(ok).is_empty());
        let bad = "iwlwifi 0000:00:14.3: Direct firmware load for iwlwifi-so-a0-gf-a0-59.ucode failed with error -2\niwlwifi 0000:00:14.3: no suitable firmware found!";
        assert_eq!(parse_missing(bad).len(), 1);
    }

    #[test]
    fn recommended_formats() {
        assert_eq!(parse_recommended("nvidia-driver-580 linux-modules-nvidia-580-generic-hwe-24.04\n").len(), 2);
        assert_eq!(parse_recommended("nvidia-driver-580, (kernel modules provided by linux-modules-nvidia-580-generic)"), ["nvidia-driver-580", "linux-modules-nvidia-580-generic"]);
    }
}
