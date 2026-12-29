#!/bin/bash
# Builds orlithen-desktop_VERSION_amd64.deb into $1
set -e
cd "$(dirname "$0")"
OUT=$1; V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release --target-dir ../target
D=$(mktemp -d); cp -a desktop/. $D/; mkdir -p $D/{DEBIAN,usr/bin,usr/share/doc/orlithen-desktop}
B=../target/release
install -m755 $B/orl $D/usr/bin/orl
install -m755 $B/orlithen-shell $D/usr/lib/orlithen/shell
install -m755 $B/orlithen-session $D/usr/lib/orlithen/session
chmod 755 $D/usr/lib/orlithen/* $D/etc/grub.d/*
for n in drivers menu quick settings software setup welcome; do ln -s ../lib/orlithen/shell $D/usr/bin/orlithen-$n; done
mkdir -p $D/usr/share/bash-completion/completions
cat > $D/usr/share/bash-completion/completions/orl <<'C'
_orl(){ local c=${COMP_WORDS[COMP_CWORD]}
  if [ $COMP_CWORD = 1 ]; then COMPREPLY=($(compgen -W "install remove update check search info list drivers gaming clean help" -- "$c"))
  else case ${COMP_WORDS[1]} in
    install|info) COMPREPLY=($(apt-cache --no-generate pkgnames "$c" 2>/dev/null)) ;;
    remove) COMPREPLY=($(orl list 2>/dev/null | grep -- "^$c")) ;;
  esac; fi; }
complete -F _orl orl
C
cat > $D/usr/share/doc/orlithen-desktop/copyright <<'C'
Orlithen desktop, orl and artwork: Copyright 2026 Umbrilogue, GPL-3.0-or-later.
See /usr/share/common-licenses/GPL-3.
GTK theme: based on Adwaita from GTK 3 (GNOME project), recoloured, LGPL-2.1-or-later.
See /usr/share/common-licenses/LGPL-2.1.
C
cat > $D/DEBIAN/control <<C
Package: orlithen-desktop
Version: $V
Architecture: amd64
Maintainer: Umbrilogue <noreply@users.noreply.github.com>
Section: x11
Priority: optional
Protected: yes
Installed-Size: $(du -sk $D | cut -f1)
Depends: libc6, libgtk-3-0t64, linux-image-generic-hwe-24.04 | linux-image-generic, systemd-sysv, network-manager, lightdm, lightdm-gtk-greeter, xserver-xorg-core, xserver-xorg-input-libinput, openbox, tint2, feh, xcape, dunst, policykit-1-gnome, pkexec, polkitd, sudo, curl, ca-certificates, gnupg, x11-xserver-utils, pipewire, pipewire-pulse, wireplumber, papirus-icon-theme, fonts-inter, dmz-cursor-theme, grub2-common, grub-efi-amd64-signed, shim-signed, ntfs-3g, fdisk, plymouth, dbus-x11, libnotify-bin, pciutils, ubuntu-drivers-common, xinput, steam-devices, mesa-vulkan-drivers
Recommends: gamemode, mangohud, power-profiles-daemon, orlithen-play, thunar, xfce4-terminal, mousepad, network-manager-gnome, orlithen, orlithen-connect
Description: The Orlithen OS desktop
 Panel, menu, settings, software, the orl package manager and the Orlithen look.
C
(cd $D && find etc -type f | sed 's#^#/#') > $D/DEBIAN/conffiles
cat > $D/DEBIAN/preinst <<'C'
#!/bin/sh
set -e
dpkg-divert --package orlithen-desktop --quiet --rename --divert /usr/lib/os-release.ubuntu --add /usr/lib/os-release
C
cat > $D/DEBIAN/postinst <<'C'
#!/bin/sh
set -e
gtk-update-icon-cache -qf /usr/share/icons/hicolor 2>/dev/null || true
update-desktop-database -q 2>/dev/null || true
# Other programs look up the version here.
v=$(. /usr/lib/os-release; echo "$VERSION_ID")
if [ -n "$2" ] && grep -q "^DISTRIB_ID=Orlithen" /etc/lsb-release 2>/dev/null; then
  sed -i "s/^DISTRIB_RELEASE=.*/DISTRIB_RELEASE=$v/; s/^DISTRIB_DESCRIPTION=.*/DISTRIB_DESCRIPTION=\"Orlithen OS $v\"/" /etc/lsb-release
  printf 'Orlithen OS %s \\n \\l\n\n' "$v" > /etc/issue; echo "Orlithen OS $v" > /etc/issue.net
fi
systemctl enable orlithen-graphics.service >/dev/null 2>&1 || true
# The start image has to learn that nouveau no longer loads by itself.
if [ "$1" = configure ] && [ -n "$2" ] && dpkg --compare-versions "$2" lt 0.4.1 && ls /boot/initrd.img-* >/dev/null 2>&1; then update-initramfs -u -k all || true; fi
# The desktop that is running now is still the old one.
if [ "$1" = configure ] && [ -n "$2" ] && [ ! -e /run/orlithen-live ]; then : > /run/reboot-required || true; fi
if [ -d /boot/grub/themes/orlithen ]; then cp -r /usr/share/grub/themes/orlithen /boot/grub/themes/; fi
C
cat > $D/DEBIAN/postrm <<'C'
#!/bin/sh
set -e
if [ "$1" = remove ]; then dpkg-divert --package orlithen-desktop --quiet --rename --remove /usr/lib/os-release; fi
C
chmod 755 $D/DEBIAN/{preinst,postinst,postrm}
mv $D/usr/share/orlithen/os-release $D/usr/lib/os-release
chown -R root:root $D; find $D -type d -exec chmod 755 {} +
mkdir -p $OUT; dpkg-deb -Zxz -b $D $OUT/orlithen-desktop_${V}_amd64.deb; rm -rf $D
