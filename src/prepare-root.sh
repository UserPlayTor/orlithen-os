#!/bin/bash
# Step 1: makes work/root, the plain system under Orlithen OS, from Ubuntu's packages.
# Needs root, debootstrap and internet. Step 2 is package.sh, step 3 is build-iso.sh.
set -Eeuo pipefail
trap 'echo "failed at line $LINENO" >&2' ERR
S=$(cd "$(dirname "$0")/.." && pwd); R=$S/work/root
[ ! -e "$R" ] || { echo "$R exists already; remove it first."; exit 1; }
mkdir -p "$S/work"; cp "$S/src/chroot.sh" "$S/chroot.sh" 2>/dev/null || true
debootstrap --variant=minbase --arch=amd64 --components=main,universe,restricted noble "$R" http://archive.ubuntu.com/ubuntu
rm -f $R/etc/apt/sources.list
cat > $R/etc/apt/sources.list.d/ubuntu.sources <<'F'
Types: deb
URIs: http://archive.ubuntu.com/ubuntu/
Suites: noble noble-updates
Components: main universe restricted multiverse
Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg

Types: deb
URIs: http://security.ubuntu.com/ubuntu/
Suites: noble-security
Components: main universe restricted multiverse
Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg
F
cat > $R/etc/apt/apt.conf.d/90orlithen <<'F'
APT::Install-Recommends "false";
APT::Install-Suggests "false";
Acquire::Languages "none";
Acquire::Retries "3";
F
cat > $R/etc/apt/preferences.d/no-snap <<'F'
Package: snapd
Pin: release *
Pin-Priority: -10
F
cat > $R/etc/dpkg/dpkg.cfg.d/orlithen <<'F'
path-exclude=/usr/share/doc/*
path-include=/usr/share/doc/*/copyright
path-exclude=/usr/share/man/*
path-exclude=/usr/share/info/*
path-exclude=/usr/share/icons/Papirus/*
path-exclude=/usr/share/icons/Papirus-Light/*
path-include=/usr/share/icons/Papirus/symbolic/*
path-include=/usr/share/icons/Papirus/index.theme
path-include=/usr/share/icons/Papirus/64x64/*
path-include=/usr/share/icons/Papirus/48x48/*
path-include=/usr/share/icons/Papirus/32x32/*
path-include=/usr/share/icons/Papirus/24x24/*
path-include=/usr/share/icons/Papirus/22x22/*
path-include=/usr/share/icons/Papirus/16x16/*
F
echo force-unsafe-io > $R/etc/dpkg/dpkg.cfg.d/zz-build
printf '#!/bin/sh\nexit 101\n' > $R/usr/sbin/policy-rc.d; chmod +x $R/usr/sbin/policy-rc.d
cp /etc/resolv.conf $R/etc/resolv.conf
"$S/chroot.sh" "$R" bash -c 'set -e
apt-get update -q
apt-get dist-upgrade -y -q
apt-get install -y -q gamemode mangohud power-profiles-daemon mesa-utils libayatana-appindicator3-1 pci.ids mesa-vulkan-drivers vulkan-tools ubuntu-drivers-common steam-devices xinput linux-firmware-amd-graphics linux-firmware-amd-misc linux-firmware-intel-graphics linux-firmware-intel-misc linux-firmware-intel-wireless linux-firmware-realtek linux-firmware-mediatek linux-firmware-broadcom-wireless firmware-sof-signed alsa-utils shim-signed grub-efi-amd64-signed grub-efi-amd64 ntfs-3g fdisk \
adwaita-icon-theme apt base-files base-passwd bash bash-completion bsdutils busybox-initramfs ca-certificates console-setup coreutils curl dash dbus \
dbus-user-session dbus-x11 debconf debianutils diffutils dmz-cursor-theme dosfstools dpkg dunst e2fsprogs efibootmgr feh ffmpeg file findutils \
fonts-dejavu-core fonts-inter fonts-jetbrains-mono fonts-noto-color-emoji gcc-14-base gnome-keyring gnupg gpgv grep grub-common grub-efi-amd64-bin \
grub-pc-bin grub2-common gstreamer1.0-gl gstreamer1.0-libav gvfs gvfs-backends gzip hostname init-system-helpers initramfs-tools iproute2 \
iputils-ping kbd kmod less libacl1 libapt-pkg6.0t64 libassuan0 libattr1 libaudit-common libaudit1 libblkid1 libbz2-1.0 libc-bin libc6 libcap-ng0 \
libcap2 libcom-err2 libcrypt1 libdebconfclient0 libext2fs2t64 libffi8 libgcc-s1 libgcrypt20 libgmp10 libgnutls30t64 libgpg-error0 libhogweed6t64 \
libidn2-0 liblz4-1 liblzma5 libmd0 libmount1 libncursesw6 libnettle8t64 libnotify-bin libnpth0t64 libp11-kit0 libpam-gnome-keyring libpam-modules \
libpam-modules-bin libpam-runtime libpam-systemd libpam0g libpcre2-8-0 libproc2-0 librsvg2-common libseccomp2 libselinux1 libsemanage-common \
libsemanage2 libsepol2 libsmartcols1 libss2 libssl3t64 libstdc++6 libsystemd0 libtasn1-6 libtinfo6 libudev1 libunistring5 libuuid1 libxxhash0 \
libzstd1 lightdm lightdm-gtk-greeter linux-firmware-minimal linux-image-generic-hwe-24.04 live-boot live-boot-initramfs-tools locales login logsave mawk mount \
mousepad nano ncurses-base ncurses-bin netbase network-manager network-manager-gnome openbox os-prober papirus-icon-theme parted passwd perl-base \
pipewire pipewire-alsa pipewire-pulse pkexec plymouth policykit-1-gnome polkitd procps ristretto rtkit sed sensible-utils squashfs-tools sudo \
systemd-sysv systemd-timesyncd systemd-zram-generator sysvinit-utils tar thunar thunar-volman tint2 tumbler tzdata ubuntu-keyring udev unzip \
util-linux virtualbox-guest-utils virtualbox-guest-x11 wireplumber wpasupplicant x11-utils x11-xserver-utils xarchiver xauth xcape xdg-user-dirs \
xdg-utils xfce4-screenshooter xfce4-taskmanager xfce4-terminal xinit xkb-data xserver-xorg-core xserver-xorg-input-libinput \
xz-utils yt-dlp zip zlib1g zstd'
