# Orlithen OS

A lightweight Linux system by Umbrilogue, with its own desktop, its own package manager (`orl`), a driver finder and one-click gaming setup. Built on Ubuntu 24.04 LTS packages.

![The Orlithen OS desktop](docs/desktop.png)

**Before you start:** back up your files before you install it on a real computer.

- **Download:** the ISO is on the [Releases page](https://github.com/UserPlayTor/orlithen-os/releases)
- **Guide:** [Orlithen OS guide (PDF)](docs/Orlithen-OS-Guide.pdf) covers installing, dual boot, every command and fixing problems

## orl in short

| Command | What it does |
| --- | --- |
| `orl install <app>` | Install apps |
| `orl remove <app>` | Remove apps |
| `orl update` | Update the system and all apps |
| `orl check` | See if there are updates |
| `orl search <words>` | Find apps |
| `orl drivers install` | Install every missing driver |
| `orl gaming` | Set up Steam and gaming tools |

## Build the ISO

On Ubuntu 24.04, with [Rust](https://rustup.rs) installed and about 15 GB free:

```
sudo ./build.sh deps
sudo env "PATH=$PATH" "HOME=$HOME" ./build.sh
```

The ISO ends up in `out/`. On GitHub, the owner can build and publish it with **Actions > Build the ISO > Run workflow**.

| Folder | What it is |
| --- | --- |
| `src/orl/` | The package manager (Rust) |
| `src/shell/` | App menu, Settings, Software, Drivers and installer (Rust, GTK 3) |
| `src/session/` | Keeps the wallpaper right when the screen changes size (Rust) |
| `src/desktop/` | Panel, window manager, login, boot screen, live session, install script |
| `src/theme/`, `src/art/` | GTK theme, and the script that draws the wallpapers |
| `apps/` | Orlithen's apps as ready-made packages |

For a new version, raise it in `src/Cargo.toml`, `src/desktop/usr/share/orlithen/os-release` and `src/build-iso.sh`.

## Licence

Copyright 2026 Umbrilogue. The OS source is free software under the [GNU GPL, version 3 or later](LICENSE). The GTK theme is based on Adwaita from the GNOME project (LGPL 2.1 or later). The packages in `apps/` (Orlithen Browser, Orlithen Connect, Orlithen Play, Hollowmere Asylum) are included for the build but are not open source. Ubuntu's packages keep their own licences.

Orlithen OS comes with no warranty, and is not made or endorsed by Canonical or the Ubuntu project.
