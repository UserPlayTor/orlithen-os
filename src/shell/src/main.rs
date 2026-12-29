//! The Orlithen desktop's own windows. One program, started under several names.
mod drivers;
mod installer;
mod menu;
mod quick;
mod settings;
mod software;
mod util;

fn main() {
    let mut args = std::env::args();
    let me = args.next().unwrap_or_default();
    let name = me.rsplit('/').next().unwrap_or("").to_string();
    let arg = args.next().unwrap_or_default();
    if gtk::init().is_err() {
        eprintln!("{name}: no display");
        std::process::exit(1);
    }
    // The background check draws nothing.
    if name == "orlithen-drivers" && arg == "check" {
        return drivers::check();
    }
    if name == "orlithen-software" && arg == "check" {
        return software::check();
    }
    util::style();
    match name.as_str() {
        "orlithen-menu" => menu::open(),
        "orlithen-quick" => quick::open(),
        "orlithen-settings" => settings::open(&arg),
        "orlithen-software" => software::open(&arg),
        "orlithen-drivers" => drivers::open(),
        "orlithen-setup" => installer::open(),
        "orlithen-welcome" => installer::welcome(),
        _ => {
            eprintln!("Start me as orlithen-menu, -quick, -settings, -software or -setup");
            std::process::exit(2);
        }
    }
    gtk::main();
}
