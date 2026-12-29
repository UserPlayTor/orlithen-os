#!/bin/bash
# Builds the Orlithen OS ISO from source: sudo ./build.sh
# For Ubuntu 24.04, with about 15 GB of free disk space and an internet connection.
set -Eeuo pipefail
cd "$(dirname "$(realpath "$0")")"
[ "$(id -u)" = 0 ] || { echo "Please run: sudo ./build.sh"; exit 1; }
V=$(sed -n 's/^version = "\(.*\)"/\1/p' src/Cargo.toml | head -1)
if [ "${1:-}" = deps ]; then
  apt-get update -q
  apt-get install -y -q build-essential pkg-config libgtk-3-dev debootstrap squashfs-tools xorriso mtools dosfstools grub-pc-bin grub-efi-amd64-bin grub-common librsvg2-bin
  exit
fi
(cd apps && sha256sum -c --quiet SHA256SUMS)
mkdir -p out
[ -e work/root ] || src/prepare-root.sh
[ -e chroot.sh ] || cp src/chroot.sh chroot.sh
src/package.sh "$PWD/out"
src/build-iso.sh "$PWD/out/orlithen-os-$V-amd64.iso"
(cd out && sha256sum "orlithen-os-$V-amd64.iso" > "orlithen-os-$V-amd64.iso.sha256")
echo "Done: out/orlithen-os-$V-amd64.iso"
