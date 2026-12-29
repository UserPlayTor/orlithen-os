//! orl - the Orlithen OS package manager.
//!
//! A small, friendly front end. The heavy lifting (dependencies, signatures,
//! unpacking) is done by APT and dpkg against Ubuntu's library; Orlithen's own
//! apps come from their GitHub releases and are checked against the published
//! SHA-256 before they are installed.

mod drivers;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{self, BufRead, BufReader, IsTerminal, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::process::CommandExt;
use std::process::{exit, Command, Stdio};
use std::time::{Duration, SystemTime};

const STAMP: &str = "/var/lib/orl/refreshed";
const LOG: &str = "/var/log/orl.log";
const BASE_LIST: &str = "/usr/share/orlithen/base-packages";
/// Removing this means the desktop itself would go, so orl refuses.
const CORE: &str = "orlithen-desktop";

/// Orlithen's own apps: package name, what people may call it, GitHub repository.
const OWN: &[(&str, &[&str], &str)] = &[
    ("orlithen", &["orlithen-browser"], "UserPlayTor/orlithen-updates"),
    ("orlithen-connect", &["connect"], "UserPlayTor/orlithen-connect"),
    ("orlithen-play", &["play"], "UserPlayTor/orlithen-os"),
    ("hollowmere-asylum", &["hollowmere"], "UserPlayTor/orlithen-os"),
    (CORE, &[], "UserPlayTor/orlithen-os"),
];
/// The ones people can see and remove; the desktop itself comes last in OWN.
const APPS: usize = OWN.len() - 1;

struct Ctx {
    yes: bool,
    machine: bool,
    colour: bool,
}

type Res<T = ()> = Result<T, String>;

fn main() {
    // End quietly when output goes to something like head that stops reading.
    // SAFETY: called first thing, before any thread starts.
    unsafe { signal(13, 0) };
    let mut words = Vec::new();
    let mut c = Ctx { yes: false, machine: false, colour: io::stdout().is_terminal() };
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "-y" | "--yes" => c.yes = true,
            "--machine" => {
                c.machine = true;
                c.yes = true;
                c.colour = false;
            }
            "-h" | "--help" => words.insert(0, "help".into()),
            "-V" | "--version" => words.insert(0, "version".into()),
            _ if a.starts_with('-') => fail(&c, &format!("Unknown option {a}. Try: orl help")),
            _ => words.push(a),
        }
    }
    let cmd = if words.is_empty() { "help".to_string() } else { words.remove(0) };
    let r = match cmd.as_str() {
        "install" | "add" | "i" => need(&words, "install").and_then(|_| install(&c, &words)),
        "remove" | "uninstall" | "rm" => need(&words, "remove").and_then(|_| remove(&c, &words)),
        "update" | "upgrade" | "up" => update(&c),
        "search" | "find" | "s" => need(&words, "search").and_then(|_| search(&c, &words)),
        "info" | "show" => need(&words, "info").and_then(|_| info(&c, &words[0])),
        "list" | "ls" => list(&c),
        "drivers" | "devices" => match words.first().map(String::as_str) {
            None | Some("scan" | "list") => drivers::list(&c),
            Some("install") => drivers::install(&c),
            Some(o) => Err(format!("orl drivers doesn't know \"{o}\". Try: orl drivers, or orl drivers install")),
        },
        "gaming" => drivers::gaming(&c),
        "refresh" => root().and_then(|_| refresh(&c)),
        "check" => check(&c),
        "clean" => clean(&c),
        "version" => {
            println!("orl {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "help" => {
            help(&c);
            Ok(())
        }
        other => Err(format!("orl doesn't know \"{other}\". Try: orl help")),
    };
    if let Err(e) = r {
        fail(&c, &e);
    }
}

fn help(c: &Ctx) {
    println!("{}\n", c.bold("orl - the Orlithen OS package manager"));
    for (a, b) in [
        ("orl install <app>", "Install one or more apps"),
        ("orl remove <app>", "Remove apps"),
        ("orl update", "Update the system and all apps"),
        ("orl check", "See if there are updates, without installing them"),
        ("orl search <words>", "Find apps"),
        ("orl info <app>", "Show details about an app"),
        ("orl list", "Show the apps you have added"),
        ("orl drivers", "Check your devices and their drivers"),
        ("orl drivers install", "Install every driver that's missing"),
        ("orl gaming", "Set up Steam and gaming tools"),
        ("orl clean", "Free space used by leftovers and downloads"),
    ] {
        println!("  {}  {b}", c.accent(&format!("{a:<21}")));
    }
    println!("\nAdd -y to skip the question. Details of every change are in {LOG}.");
}

impl Ctx {
    fn paint(&self, code: &str, s: &str) -> String {
        if self.colour { format!("\x1b[{code}m{s}\x1b[0m") } else { s.to_string() }
    }
    fn bold(&self, s: &str) -> String {
        self.paint("1", s)
    }
    fn accent(&self, s: &str) -> String {
        self.paint("38;5;81", s)
    }
    fn dim(&self, s: &str) -> String {
        self.paint("38;5;245", s)
    }
    fn say(&self, s: &str) {
        if self.machine { println!("SAY {s}") } else { println!("{s}") }
    }
    fn step(&self, percent: f64, s: &str) {
        let percent = percent.clamp(0.0, 100.0);
        if self.machine {
            println!("PROGRESS {percent:.0} {s}");
        } else if self.colour {
            let filled = (percent / 5.0).round() as usize;
            let bar = format!("{}{}", "━".repeat(filled), self.dim(&"━".repeat(20 - filled)));
            let text: String = s.chars().take(44).collect();
            print!("\r\x1b[K  {} {percent:>3.0}%  {text}", self.accent(&bar));
        }
        let _ = io::stdout().flush();
    }
    fn end_step(&self) {
        if self.colour {
            print!("\r\x1b[K");
            let _ = io::stdout().flush();
        }
    }
    fn ask(&self, q: &str) -> bool {
        if self.yes {
            return true;
        }
        print!("{q} [Y/n] ");
        let _ = io::stdout().flush();
        let mut s = String::new();
        // End of input is not a yes.
        if io::stdin().read_line(&mut s).unwrap_or(0) == 0 {
            println!();
            return false;
        }
        matches!(s.trim().to_lowercase().as_str(), "" | "y" | "yes")
    }
}

fn fail(c: &Ctx, e: &str) -> ! {
    if c.machine {
        println!("ERROR {e}");
    } else {
        eprintln!("{} {e}", c.paint("38;5;210", "orl:"));
    }
    exit(1)
}

fn need(w: &[String], cmd: &str) -> Res {
    if w.is_empty() { Err(format!("Tell me what to {cmd}, for example: orl {cmd} vlc")) } else { Ok(()) }
}

/// Runs the same command again through sudo when we aren't root yet.
fn root() -> Res {
    // SAFETY: geteuid has no preconditions.
    if unsafe { geteuid() } == 0 {
        return Ok(());
    }
    let e = Command::new("sudo").arg("/usr/bin/orl").args(std::env::args().skip(1)).exec();
    Err(format!("This needs administrator rights, and sudo didn't start: {e}"))
}

extern "C" {
    fn geteuid() -> u32;
    fn pipe(fds: *mut i32) -> i32;
    fn dup2(a: i32, b: i32) -> i32;
    fn signal(n: i32, handler: usize) -> usize;
}

fn out(cmd: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(cmd).args(args).env("LC_ALL", "C.UTF-8").stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

fn valid(name: &str) -> bool {
    name.len() > 1
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+-.:".contains(c))
}

fn installed_version(p: &str) -> Option<String> {
    let s = out("dpkg-query", &["-W", "-f=${db:Status-Abbrev}|${Version}", p])?;
    let (st, v) = s.split_once('|')?;
    st.starts_with("ii").then(|| v.to_string())
}

fn candidate(p: &str) -> Option<String> {
    let s = out("apt-cache", &["policy", p])?;
    let v = s.lines().find_map(|l| l.trim().strip_prefix("Candidate: "))?.to_string();
    (v != "(none)").then_some(v)
}

fn own(name: &str) -> Option<&'static (&'static str, &'static [&'static str], &'static str)> {
    OWN.iter().find(|(p, al, _)| *p == name || al.contains(&name))
}

// ---------------------------------------------------------------- APT

/// Runs apt-get quietly, turning its status stream into one progress line.
fn apt(c: &Ctx, args: &[&str], from: f64, to: f64) -> Res {
    let mut fds = [0i32; 2];
    // SAFETY: fds is a valid array of two ints.
    if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
        return Err("Couldn't start APT.".into());
    }
    // SAFETY: both descriptors were just created and are owned here only.
    let (rd, wr) = unsafe { (fs::File::from_raw_fd(fds[0]), fs::File::from_raw_fd(fds[1])) };
    let mut log = fs::OpenOptions::new().create(true).append(true).open(LOG).map_err(|e| format!("{LOG}: {e}"))?;
    let _ = writeln!(log, "\n### apt-get {}", args.join(" "));
    let wfd = wr.as_raw_fd();
    let mut cmd = Command::new("apt-get");
    cmd.args([
        "-y", "-q",
        "-o", "APT::Status-Fd=3",
        "-o", "DPkg::Lock::Timeout=120",
        "-o", "Dpkg::Options::=--force-confdef",
        "-o", "Dpkg::Options::=--force-confold",
    ])
    .args(args)
    .env("DEBIAN_FRONTEND", "noninteractive")
    .env("NEEDRESTART_MODE", "l")
    .env("LC_ALL", "C.UTF-8")
    .stdin(Stdio::null())
    .stdout(log.try_clone().map_err(|e| e.to_string())?)
    .stderr(Stdio::piped());
    // SAFETY: only async-signal-safe dup2 is called between fork and exec.
    unsafe {
        cmd.pre_exec(move || if dup2(wfd, 3) < 0 { Err(io::Error::last_os_error()) } else { Ok(()) });
    }
    let mut child = cmd.spawn().map_err(|e| format!("Couldn't start APT: {e}"))?;
    drop(wr);
    let err = child.stderr.take().unwrap();
    let mut elog = log;
    let errs = std::thread::spawn(move || {
        let mut v = Vec::new();
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            let _ = writeln!(elog, "{l}");
            if let Some(e) = l.strip_prefix("E: ") {
                v.push(e.to_string());
            }
        }
        v
    });
    // Downloads fill the first 60% of the bar, unpacking the rest.
    let downloads = args.first() != Some(&"update");
    for l in BufReader::new(rd).lines().map_while(Result::ok) {
        let mut f = l.splitn(4, ':');
        let (kind, _, pc, text) = (f.next().unwrap_or(""), f.next(), f.next().unwrap_or(""), f.next().unwrap_or(""));
        let Ok(pc) = pc.trim().parse::<f64>() else { continue };
        let part = match (kind, downloads) {
            ("dlstatus", true) => pc * 0.6,
            ("pmstatus", _) => 60.0 + pc * 0.4,
            ("dlstatus", false) => pc,
            _ => continue,
        };
        let text = if kind == "dlstatus" { if downloads { "Downloading" } else { "Refreshing the app list" } } else { text };
        c.step(from + (to - from) * part / 100.0, text);
    }
    let st = child.wait().map_err(|e| e.to_string())?;
    let errs = errs.join().unwrap_or_default();
    c.end_step();
    if st.success() {
        return Ok(());
    }
    let all = errs.join(" ");
    Err(if all.contains("Could not resolve") || all.contains("Temporary failure") || all.contains("Could not connect") {
        "Can't reach the internet. Check your connection and try again.".into()
    } else if all.contains("enough free space") {
        "There isn't enough free disk space for this.".into()
    } else {
        format!("{}\nDetails: {LOG}", errs.first().cloned().unwrap_or_else(|| "APT stopped with an error.".into()))
    })
}

fn refresh(c: &Ctx) -> Res {
    apt(c, &["update", "-o", "APT::Update::Error-Mode=any"], 0.0, 100.0)?;
    let _ = fs::create_dir_all("/var/lib/orl");
    let _ = fs::write(STAMP, "");
    Ok(())
}

fn fresh() -> bool {
    younger(1)
}

/// Was the app list refreshed in the last few days?
fn younger(days: u64) -> bool {
    fs::metadata(STAMP)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|d| d < Duration::from_secs(days * 24 * 3600))
}

/// What APT would do: (installed or upgraded, removed).
fn plan(args: &[&str]) -> Res<(Vec<String>, Vec<String>)> {
    let o = Command::new("apt-get")
        .args(["-s", "-q"])
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .output()
        .map_err(|e| e.to_string())?;
    let s = String::from_utf8_lossy(&o.stdout);
    if !o.status.success() {
        let e = String::from_utf8_lossy(&o.stderr);
        if e.contains("pkgProblemResolver") && args.first() == Some(&"remove") {
            return Err("That would remove a part Orlithen OS needs to run, so I've stopped.".into());
        }
        let first = e.lines().find_map(|l| l.strip_prefix("E: ")).unwrap_or("APT can't work out how to do this.");
        return Err(first.to_string());
    }
    let pick = |k: &str| s.lines().filter_map(|l| l.strip_prefix(k)).filter_map(|l| l.split(' ').next()).map(String::from).collect::<Vec<_>>();
    Ok((pick("Inst "), pick("Remv ")))
}

fn guard(removed: &[String]) -> Res {
    if removed.iter().any(|p| p == CORE) {
        return Err("That would remove a part Orlithen OS needs to run, so I've stopped.".into());
    }
    Ok(())
}

// ---------------------------------------------------------------- Orlithen's own apps

struct Release {
    version: String,
    url: String,
    sha256: String,
}

fn curl(args: &[&str]) -> Res<Vec<u8>> {
    let o = Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "15", "--retry", "2"])
        .args(args)
        .output()
        .map_err(|e| format!("Couldn't start curl: {e}"))?;
    if o.status.success() { Ok(o.stdout) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

/// The newest full release that has a package for this computer.
fn latest(pkg: &str, repo: &str) -> Res<Option<Release>> {
    let body = curl(&["-m", "30", &format!("https://api.github.com/repos/{repo}/releases?per_page=20")])?;
    let v: serde_json::Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    // Several packages share the OS repository, so there the file name has to match.
    let shared = OWN.iter().filter(|o| o.2 == repo).count() > 1;
    Ok(pick_release(&v, shared.then_some(pkg)))
}

fn pick_release(v: &serde_json::Value, only: Option<&str>) -> Option<Release> {
    for r in v.as_array()? {
        if r["draft"] == true || r["prerelease"] == true {
            continue;
        }
        for a in r["assets"].as_array().into_iter().flatten() {
            let name = a["name"].as_str().unwrap_or("");
            let Some(stem) = name.strip_suffix("_amd64.deb") else { continue };
            let Some((file, version)) = stem.rsplit_once('_') else { continue };
            if only.is_some_and(|p| p != file) {
                continue;
            }
            let Some(sum) = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")) else { continue };
            let Some(url) = a["browser_download_url"].as_str() else { continue };
            return Some(Release { version: version.into(), url: url.into(), sha256: sum.to_lowercase() });
        }
    }
    None
}

fn newer(a: &str, b: &str) -> bool {
    Command::new("dpkg").args(["--compare-versions", a, "gt", b]).status().is_ok_and(|s| s.success())
}

/// Downloads a release and proves it is the published file for that package.
fn fetch(c: &Ctx, pkg: &str, r: &Release) -> Res<String> {
    c.step(5.0, &format!("Downloading {pkg} {}", r.version));
    let dir = "/var/cache/orl";
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = format!("{dir}/{pkg}.deb");
    curl(&["-m", "900", "-o", &path, &r.url]).map_err(|e| format!("Couldn't download {pkg}: {e}"))?;
    let sum = out("sha256sum", &[&path]).unwrap_or_default();
    if sum.split(' ').next() != Some(r.sha256.as_str()) {
        let _ = fs::remove_file(&path);
        return Err(format!("The download of {pkg} doesn't match its published checksum, so I threw it away."));
    }
    if out("dpkg-deb", &["-f", &path, "Package"]).unwrap_or_default().trim() != pkg {
        let _ = fs::remove_file(&path);
        return Err(format!("The download isn't the {pkg} package, so I threw it away."));
    }
    c.end_step();
    Ok(path)
}

// ---------------------------------------------------------------- Firefox

/// Ubuntu only ships Firefox as a snap, so Firefox comes from Mozilla's own APT repository.
fn mozilla(c: &Ctx) -> Res {
    const KEY: &str = "/etc/apt/keyrings/packages.mozilla.org.asc";
    const PRINT: &str = "35BAA0B33E9EB396F59CA838C0BA5CE6DC6315A3";
    const LIST: &str = "/etc/apt/sources.list.d/mozilla.sources";
    if fs::metadata(LIST).is_ok() {
        return Ok(());
    }
    c.say("Firefox comes straight from Mozilla. Adding Mozilla's app library...");
    let key = curl(&["-m", "30", "https://packages.mozilla.org/apt/repo-signing-key.gpg"]).map_err(|_| "Can't reach Mozilla. Check your internet connection and try again.".to_string())?;
    let tmp = "/var/cache/orl/mozilla.asc";
    let _ = fs::create_dir_all("/var/cache/orl");
    fs::write(tmp, &key).map_err(|e| e.to_string())?;
    let shown = out("gpg", &["--homedir", "/var/cache/orl", "--batch", "--show-keys", "--with-colons", tmp]).unwrap_or_default();
    let prints: Vec<&str> = shown.lines().filter(|l| l.starts_with("fpr:")).filter_map(|l| l.split(':').nth(9)).collect();
    let keys = shown.lines().filter(|l| l.starts_with("pub:")).count();
    if keys != 1 || prints.first() != Some(&PRINT) {
        return Err("Mozilla's signing key isn't the one I expected, so I've stopped.".into());
    }
    let _ = fs::create_dir_all("/etc/apt/keyrings");
    fs::write(KEY, &key).map_err(|e| e.to_string())?;
    fs::write("/etc/apt/preferences.d/mozilla", "Package: *\nPin: origin packages.mozilla.org\nPin-Priority: 100\n\nPackage: firefox*\nPin: origin packages.mozilla.org\nPin-Priority: 1000\n").map_err(|e| e.to_string())?;
    fs::write(LIST, format!("Types: deb\nURIs: https://packages.mozilla.org/apt\nSuites: mozilla\nComponents: main\nArchitectures: amd64\nSigned-By: {KEY}\n")).map_err(|e| e.to_string())?;
    refresh(c)
}

// ---------------------------------------------------------------- commands

fn install(c: &Ctx, names: &[String]) -> Res {
    if let Some(bad) = names.iter().find(|n| !valid(n)) {
        return Err(format!("\"{bad}\" isn't a valid app name."));
    }
    root()?;
    if !fresh() {
        c.say("Refreshing the app list...");
        refresh(c)?;
    }
    let mut args: Vec<String> = Vec::new();
    let mut shown: Vec<String> = Vec::new();
    for n in names {
        if let Some((pkg, _, repo)) = own(n) {
            if installed_version(pkg).is_some() {
                c.say(&format!("{pkg} is already installed."));
                continue;
            }
            let r = latest(pkg, repo)
                .map_err(|e| format!("Couldn't check {pkg}'s releases: {e}"))?
                .ok_or(format!("{pkg} has no Linux release yet."))?;
            args.push(fetch(c, pkg, &r)?);
            shown.push(pkg.to_string());
            continue;
        }
        if n == "firefox" {
            mozilla(c)?;
        }
        if installed_version(n).is_some() {
            c.say(&format!("{n} is already installed."));
            continue;
        }
        let Some(v) = candidate(n) else {
            let near = names_like(n);
            let hint = if near.is_empty() { format!("Try: orl search {n}") } else { format!("Did you mean: {}?", near.join(", ")) };
            return Err(format!("There's no app called \"{n}\". {hint}"));
        };
        if v.contains("snap") {
            return Err(format!("Ubuntu only offers {n} as a snap, which Orlithen OS doesn't use, so it can't be installed this way."));
        }
        args.push(n.clone());
        shown.push(n.clone());
    }
    if args.is_empty() {
        return Ok(());
    }
    let mut a = vec!["install"];
    a.extend(args.iter().map(String::as_str));
    let (inst, removed) = plan(&a)?;
    guard(&removed)?;
    let extra = inst.len().saturating_sub(shown.len());
    c.say(&format!("Installing {}{}", c.bold(&shown.join(", ")), if extra > 0 { format!(" and {extra} parts it needs") } else { String::new() }));
    if !removed.is_empty() {
        c.say(&format!("This also removes: {}", removed.join(", ")));
    }
    if !c.ask("Continue?") {
        return Err("Nothing was changed.".into());
    }
    apt(c, &a, 0.0, 100.0)?;
    let _ = fs::remove_dir_all("/var/cache/orl");
    c.say(&format!("Done. {} {} ready to use.", shown.join(", "), if shown.len() == 1 { "is" } else { "are" }));
    Ok(())
}

fn remove(c: &Ctx, names: &[String]) -> Res {
    if let Some(bad) = names.iter().find(|n| !valid(n)) {
        return Err(format!("\"{bad}\" isn't a valid app name."));
    }
    let names: Vec<&str> = names.iter().map(|n| own(n).map_or(n.as_str(), |o| o.0)).collect();
    for n in &names {
        if installed_version(n).is_none() {
            return Err(format!("{n} isn't installed."));
        }
    }
    root()?;
    let mut a = vec!["remove", "--autoremove"];
    a.extend(&names);
    let (_, removed) = plan(&a)?;
    guard(&removed)?;
    let others: Vec<_> = removed.iter().filter(|r| !names.contains(&r.as_str())).cloned().collect();
    c.say(&format!("Removing {}", c.bold(&names.join(", "))));
    if !others.is_empty() {
        c.say(&format!("Also no longer needed: {}", others.join(", ")));
    }
    if !c.ask("Continue?") {
        return Err("Nothing was changed.".into());
    }
    apt(c, &a, -150.0, 100.0)?;
    c.say("Done.");
    Ok(())
}

/// Newer versions of Orlithen's own apps, and whether GitHub couldn't be reached.
fn own_updates() -> (Vec<(&'static str, String, Release)>, bool) {
    let (mut apps, mut missed) = (Vec::new(), false);
    for (pkg, _, repo) in OWN {
        let Some(have) = installed_version(pkg) else { continue };
        // Trouble with GitHub must not block system updates. A 404 means nothing is published there yet.
        match latest(pkg, repo) {
            Ok(Some(r)) if newer(&r.version, &have) => apps.push((*pkg, have, r)),
            Err(e) if !e.contains("404") => missed = true,
            _ => {}
        }
    }
    (apps, missed)
}

/// Says what `orl update` would find. The desktop runs this once a day, so there the big
/// app list is only downloaded once a week, and Orlithen's own apps are asked about each time.
fn check(c: &Ctx) -> Res {
    list_from(c, if c.machine { younger(7) } else { fresh() })?;
    let (inst, _) = plan(&["dist-upgrade"])?;
    let (apps, missed) = own_updates();
    if c.machine {
        if missed {
            return Err("Couldn't reach GitHub.".into());
        }
        println!("UPDATES {}\t{}", inst.len(), apps.iter().map(|(p, _, r)| format!("{p} {}", r.version)).collect::<Vec<_>>().join(", "));
        return Ok(());
    }
    for (p, have, r) in &apps {
        c.say(&format!("  {}  {have} -> {}", c.bold(p), r.version));
    }
    if !inst.is_empty() {
        c.say(&format!("  {} system and app updates", inst.len()));
    }
    if missed {
        c.say("Couldn't reach GitHub to check Orlithen's own apps.");
    }
    c.say(if inst.is_empty() && apps.is_empty() { "Nothing new to install." } else { "To install them: orl update" });
    Ok(())
}

/// These only start working after a restart.
fn needs_restart(p: &str) -> bool {
    ["linux-image-", "nvidia-driver-", "linux-modules-nvidia-", "libc6"].iter().any(|s| p.starts_with(s)) || p == "systemd"
}

fn update(c: &Ctx) -> Res {
    root()?;
    c.say("Checking for updates...");
    refresh(c)?;
    let (inst, removed) = plan(&["dist-upgrade"])?;
    guard(&removed)?;
    let (apps, missed) = own_updates();
    let end = if missed { "Couldn't reach GitHub to check Orlithen's own apps. Everything else is up to date." } else { "Everything is up to date." };
    if inst.is_empty() && apps.is_empty() {
        c.say(end);
        return Ok(());
    }
    for (p, have, r) in &apps {
        c.say(&format!("  {}  {have} -> {}", c.bold(p), r.version));
    }
    if !inst.is_empty() {
        c.say(&format!("  {} system and app updates", inst.len()));
    }
    if !removed.is_empty() {
        c.say(&format!("  This also removes: {}", removed.join(", ")));
    }
    if !c.ask("Update now?") {
        return Err("Nothing was changed.".into());
    }
    if !inst.is_empty() {
        apt(c, &["dist-upgrade"], 0.0, 90.0)?;
    }
    for (p, _, r) in &apps {
        let f = fetch(c, p, r)?;
        apt(c, &["install", &f], 90.0, 100.0)?;
    }
    let _ = fs::remove_dir_all("/var/cache/orl");
    let _ = apt(c, &["clean"], 100.0, 100.0);
    if inst.iter().any(|p| needs_restart(p)) {
        let _ = fs::write("/run/reboot-required", "");
    }
    c.say(&format!("Done. {end}"));
    if fs::metadata("/run/reboot-required").is_ok() {
        c.say("Restart your computer to finish.");
    }
    Ok(())
}

fn names_like(n: &str) -> Vec<String> {
    let q = regex_safe(n);
    let mut v: Vec<String> = out("apt-cache", &["search", "--names-only", &q])
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split(" - ").next())
        .map(String::from)
        .collect();
    v.sort_by_key(|s| s.len());
    v.truncate(3);
    v
}

fn regex_safe(s: &str) -> String {
    s.chars().flat_map(|c| if c.is_alphanumeric() || c == '-' || c == ' ' { vec![c] } else { vec!['\\', c] }).collect()
}

fn installed_set() -> HashSet<String> {
    out("dpkg-query", &["-W", "-f=${db:Status-Abbrev}|${Package}\n"])
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('|'))
        .filter(|(s, _)| s.starts_with("ii"))
        .map(|(_, p)| p.to_string())
        .collect()
}

/// Lower is better: exact name, name starts with it, name contains it, description only.
fn rank(name: &str, q: &str) -> (u8, bool, usize) {
    let r = if name == q { 0 } else if name.starts_with(q) { 1 } else if name.contains(q) { 2 } else { 3 };
    let part = name.starts_with("lib") || ["-dev", "-doc", "-data", "-dbg", "-common", "-l10n"].iter().any(|s| name.ends_with(s));
    (r, part, name.len())
}

/// Downloads the app list if this system has never had one.
fn have_list(c: &Ctx) -> Res {
    list_from(c, fs::metadata(STAMP).is_ok())
}

/// Downloads the app list unless the one here is good enough.
fn list_from(c: &Ctx, good: bool) -> Res {
    if !good {
        // A new system starts without the list, to keep the ISO small.
        if !c.machine {
            c.say("Refreshing the app list...");
        }
        let st = if unsafe { geteuid() } == 0 {
            refresh(c)?;
            true
        } else {
            let cmd: &[&str] = if c.machine { &["pkexec", "/usr/lib/orlithen/refresh-apps"] } else { &["sudo", "/usr/bin/orl", "refresh"] };
            Command::new(cmd[0]).args(&cmd[1..]).stdout(if c.machine { Stdio::null() } else { Stdio::inherit() }).status().is_ok_and(|s| s.success())
        };
        if !st {
            return Err("I need the app list first. Check your internet connection.".into());
        }
    }
    Ok(())
}

fn search(c: &Ctx, words: &[String]) -> Res {
    have_list(c)?;
    let q: Vec<String> = words.iter().map(|w| regex_safe(&w.to_lowercase())).collect();
    let mut a = vec!["search"];
    a.extend(q.iter().map(String::as_str));
    let found = out("apt-cache", &a).ok_or("The search didn't work.")?;
    let key = words.join("-").to_lowercase();
    let mut hits: BTreeMap<String, String> = found.lines().filter_map(|l| l.split_once(" - ")).map(|(n, d)| (n.into(), d.into())).collect();
    for (p, al, _) in &OWN[..APPS] {
        if p.contains(&key) || al.iter().any(|a| a.contains(&key)) {
            hits.insert(p.to_string(), match *p {
                "orlithen" => "Orlithen Browser - a browser beyond the ordinary",
                "orlithen-connect" => "Orlithen Connect - peer-to-peer messenger",
                "orlithen-play" => "Orlithen Play - game library and performance tools",
                _ => "Hollowmere Asylum - first-person horror game",
            }.into());
        }
    }
    let mut hits: Vec<_> = hits.into_iter().collect();
    hits.sort_by_key(|(n, _)| rank(n, &key));
    let have = installed_set();
    if c.machine {
        for (n, d) in hits.iter().take(60) {
            println!("HIT {n}\t{}\t{d}", u8::from(have.contains(n)));
        }
        return Ok(());
    }
    if hits.is_empty() {
        return Err(format!("Nothing found for \"{}\".", words.join(" ")));
    }
    for (n, d) in hits.iter().take(20) {
        let mark = if have.contains(n) { c.paint("38;5;115", " installed") } else { String::new() };
        println!("{}{mark}\n  {}", c.accent(n), c.dim(d));
    }
    if hits.len() > 20 {
        println!("\n{} more. Add another word to narrow it down.", hits.len() - 20);
    }
    Ok(())
}

fn info(c: &Ctx, n: &str) -> Res {
    if !valid(n) {
        return Err(format!("\"{n}\" isn't a valid app name."));
    }
    let n = own(n).map_or(n, |o| o.0);
    let have = installed_version(n);
    if have.is_none() {
        have_list(c)?;
    }
    let s = out("apt-cache", &["show", "--no-all-versions", n])
        .filter(|s| !s.is_empty())
        .or_else(|| out("dpkg-query", &["-s", n]))
        .ok_or(format!("There's no app called \"{n}\"."))?;
    let get = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)).unwrap_or("").trim().to_string();
    println!("{}  {}", c.bold(n), get("Description:"));
    println!("  Version    {}", get("Version:"));
    println!("  Installed  {}", have.unwrap_or_else(|| "no".into()));
    if let Ok(k) = get("Installed-Size:").parse::<f64>() {
        println!("  Size       {:.1} MB", k / 1024.0);
    }
    let home = get("Homepage:");
    if !home.is_empty() {
        println!("  Website    {home}");
    }
    Ok(())
}

fn list(c: &Ctx) -> Res {
    let base: BTreeSet<String> = fs::read_to_string(BASE_LIST).unwrap_or_default().lines().map(String::from).collect();
    let mine: BTreeSet<String> = out("apt-mark", &["showmanual"]).unwrap_or_default().lines().map(String::from).collect();
    let mut own_apps: Vec<&str> = OWN[..APPS].iter().map(|o| o.0).filter(|p| installed_version(p).is_some()).collect();
    own_apps.extend(mine.iter().map(String::as_str).filter(|p| !base.contains(*p) && own(p).is_none()));
    for p in &own_apps {
        println!("{}{p}", if c.machine { "HAVE " } else { "" });
    }
    if own_apps.is_empty() && !c.machine {
        println!("You haven't added any apps yet. Try: orl search game");
    }
    Ok(())
}

fn clean(c: &Ctx) -> Res {
    root()?;
    let (_, removed) = plan(&["autoremove"])?;
    guard(&removed)?;
    if !removed.is_empty() {
        c.say(&format!("No longer needed: {}", removed.join(", ")));
        if !c.ask("Remove them?") {
            return Err("Nothing was changed.".into());
        }
        apt(c, &["autoremove"], -150.0, 100.0)?;
    }
    apt(c, &["clean"], 100.0, 100.0)?;
    let _ = fs::remove_dir_all("/var/cache/orl");
    c.say("All clean.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for ok in ["vlc", "g++", "libstdc++6", "0ad", "python3.12"] {
            assert!(valid(ok), "{ok}");
        }
        for bad in ["", "-y", "a b", "../x", "x;y", "x/y", "Vlc"] {
            assert!(!valid(bad), "{bad}");
        }
    }

    #[test]
    fn restarts() {
        assert!(needs_restart("linux-image-7.0.0-57-generic") && needs_restart("nvidia-driver-580") && needs_restart("libc6"));
        assert!(!needs_restart("vlc") && !needs_restart("systemd-timesyncd"));
    }

    #[test]
    fn ranking() {
        let mut v = ["libvlc-dev", "browser-plugin-vlc", "vlc-data", "vlc", "phonon"];
        v.sort_by_key(|n| rank(n, "vlc"));
        assert_eq!(v[0], "vlc");
        assert_eq!(v[4], "phonon");
    }

    #[test]
    fn finds_the_right_package_in_a_shared_repository() {
        let v = serde_json::json!([{"assets": [
            {"name": "hollowmere-asylum_1.0.1_amd64.deb", "digest": "sha256:aa", "browser_download_url": "https://x/g"},
            {"name": "orlithen-desktop_0.4.0_amd64.deb", "digest": "sha256:bb", "browser_download_url": "https://x/d"}
        ]}]);
        assert_eq!(pick_release(&v, Some(CORE)).unwrap().version, "0.4.0");
        assert_eq!(pick_release(&v, Some("hollowmere-asylum")).unwrap().version, "1.0.1");
        assert!(pick_release(&v, Some("orlithen")).is_none());
        assert_eq!(OWN[APPS].0, CORE);
    }

    #[test]
    fn skips_releases_without_linux_or_checksum() {
        let v = serde_json::json!([
            {"assets": [{"name": "Setup.exe", "digest": "sha256:aa", "browser_download_url": "https://x/1"}]},
            {"prerelease": true, "assets": [{"name": "a_9_amd64.deb", "digest": "sha256:aa", "browser_download_url": "https://x/2"}]},
            {"assets": [{"name": "a_3_amd64.deb", "digest": null, "browser_download_url": "https://x/3"}]},
            {"assets": [{"name": "Orlithen.Connect_0.7.2_amd64.deb", "digest": "sha256:BB", "browser_download_url": "https://x/4"}]}
        ]);
        let r = pick_release(&v, None).unwrap();
        assert_eq!((r.version.as_str(), r.url.as_str(), r.sha256.as_str()), ("0.7.2", "https://x/4", "bb"));
    }
}
