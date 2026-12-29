#!/bin/bash
# Turns the prepared root (work/root) plus our packages into the ISO.
# usage: build-iso.sh OUT.iso   (needs root)
set -Eeuo pipefail
trap 'echo "failed at line $LINENO" >&2' ERR
S=$(cd "$(dirname "$0")/.." && pwd); W=$S/work; ISO=$1
C="$S/chroot.sh $W/live"
rm -rf $W/live $W/iso; cp -a $W/root $W/live
mkdir -p $W/live/debs; cp $S/out/*.deb $S/apps/*.deb $W/live/debs/
$C bash -c 'set -e
apt-get install -y -q -o Dpkg::Options::=--force-overwrite /debs/*.deb
cat > /etc/lsb-release <<L
DISTRIB_ID=Orlithen
DISTRIB_RELEASE=0.4.2
DISTRIB_CODENAME=noble
DISTRIB_DESCRIPTION="Orlithen OS 0.4.2"
L
printf "Orlithen OS 0.4.2 \\\\n \\\\l\n\n" > /etc/issue; echo "Orlithen OS 0.4.2" > /etc/issue.net
rm -f /etc/update-motd.d/* /etc/legal
echo orlithen > /etc/hostname
printf "127.0.0.1 localhost\n127.0.1.1 orlithen\n::1 localhost ip6-localhost ip6-loopback\n" > /etc/hosts
sed -i "s/^# *en_US.UTF-8/en_US.UTF-8/" /etc/locale.gen; locale-gen >/dev/null
echo LANG=en_US.UTF-8 > /etc/default/locale
ln -sfn /usr/share/zoneinfo/Etc/UTC /etc/localtime; echo Etc/UTC > /etc/timezone
F=/usr/share/fonts/opentype/inter/Inter-Regular.otf
for s in 16 20; do grub-mkfont -s $s -n "Inter" -o /usr/share/grub/themes/orlithen/inter$s.pf2 $F; done
grub-mkfont -s 16 -o /usr/share/grub/themes/orlithen/unicode.pf2 /usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf
plymouth-set-default-theme orlithen 2>/dev/null || {
  update-alternatives --install /usr/share/plymouth/themes/default.plymouth default.plymouth /usr/share/plymouth/themes/orlithen/orlithen.plymouth 200; }
printf "FRAMEBUFFER=y\n" > /etc/initramfs-tools/conf.d/splash
systemctl enable orlithen-graphics.service orlithen-live.service lightdm.service NetworkManager.service systemd-timesyncd.service
systemctl disable apt-daily.timer apt-daily-upgrade.timer dpkg-db-backup.timer NetworkManager-wait-online.service e2scrub_all.timer 2>/dev/null || true
systemctl set-default graphical.target
# Only our session on the login screen.
rm -f /usr/share/xsessions/openbox*.desktop
# Entries that only clutter the app list.
for d in software-properties-drivers feh tint2 tint2conf openbox xfce4-about thunar-bulk-rename thunar-settings thunar-volman-settings nm-connection-editor lightdm-gtk-greeter-settings xfce4-terminal-settings org.xfce.mousepad-settings yelp python3.12 ; do
  f=/usr/share/applications/$d.desktop; [ -f $f ] && { grep -q ^NoDisplay= $f && sed -i "s/^NoDisplay=.*/NoDisplay=true/" $f || sed -i "/^\[Desktop Entry\]/a NoDisplay=true" $f; } || true; done
fc-cache -f
# Users and groups that packages expect at first start, which our images skip (gamemode).
systemd-sysusers; getent group gamemode >/dev/null
# The packaged file stops the clock service even on computers that are not VirtualBox.
if grep -q ^Conflicts=systemd-timesyncd /usr/lib/systemd/system/virtualbox-guest-utils.service; then sed /^Conflicts=/d /usr/lib/systemd/system/virtualbox-guest-utils.service > /etc/systemd/system/virtualbox-guest-utils.service; fi
# Shorter names in the start menu.
sed -i "s/ GNU\/Linux\"/\"/" /etc/grub.d/10_linux; ! grep -q "DISTRIBUTOR} GNU" /etc/grub.d/10_linux
touch /etc/skel/.sudo_as_admin_successful
apt-mark showmanual | sort > /usr/share/orlithen/base-packages
update-initramfs -u -k all
apt-get clean
'
R=$W/live
rm -rf $R/debs $R/var/lib/apt/lists/* $R/var/cache/apt/*.bin $R/var/cache/debconf/*-old $R/var/lib/dpkg/*-old $R/tmp/* $R/var/tmp/* $R/root/.bash_history $R/usr/sbin/policy-rc.d $R/etc/dpkg/dpkg.cfg.d/zz-build
find $R/var/log -type f -delete
: > $R/etc/machine-id; rm -f $R/var/lib/dbus/machine-id $R/etc/resolv.conf $R/var/lib/systemd/random-seed
ln -s /run/NetworkManager/resolv.conf $R/etc/resolv.conf
touch $R/etc/.updated $R/var/.updated
mkdir -p $W/iso/live $W/iso/boot/grub/themes
KV=$(ls $R/lib/modules | sort -V | tail -1)
cp $R/boot/vmlinuz-$KV $W/iso/live/vmlinuz; mv $R/boot/initrd.img-$KV $W/iso/live/initrd
rm -f $R/boot/initrd.img*
cp -r $R/usr/share/grub/themes/orlithen $W/iso/boot/grub/themes/
cat > $W/iso/boot/grub/grub.cfg <<'G'
insmod all_video
insmod gfxterm
insmod png
loadfont /boot/grub/themes/orlithen/unicode.pf2
loadfont /boot/grub/themes/orlithen/inter16.pf2
loadfont /boot/grub/themes/orlithen/inter20.pf2
set gfxmode=auto
set gfxpayload=keep
terminal_output gfxterm
set theme=/boot/grub/themes/orlithen/theme.txt
set default=0
set timeout=5
menuentry "Start Orlithen OS" {
  linux /live/vmlinuz boot=live quiet splash loglevel=3 vt.global_cursor_default=0 preempt=full
  initrd /live/initrd
}
menuentry "Start with basic graphics" {
  linux /live/vmlinuz boot=live nomodeset
  initrd /live/initrd
}
menuentry "Show details while starting" {
  linux /live/vmlinuz boot=live
  initrd /live/initrd
}
G
mksquashfs $R $W/iso/live/filesystem.squashfs -comp zstd -Xcompression-level 19 -b 1M -noappend -quiet -no-progress
# Start files. UEFI goes through Microsoft-signed shim and Ubuntu-signed GRUB, so
# the ISO starts with Secure Boot on; older PCs use the BIOS image.
G=$W/iso/boot/grub; SG=$R/usr/lib/grub/x86_64-efi-signed
cp -r /usr/lib/grub/i386-pc $G/; cp -r /usr/lib/grub/x86_64-efi $G/
grub-mkimage -O i386-pc-eltorito -p /boot/grub -o $G/i386-pc/eltorito.img biosdisk iso9660 part_gpt part_msdos fat normal linux configfile search search_fs_file
mkdir -p $W/iso/EFI/boot
cp $R/usr/lib/shim/shimx64.efi.signed.latest $W/iso/EFI/boot/bootx64.efi
cp $SG/gcdx64.efi.signed $W/iso/EFI/boot/grubx64.efi
cp $R/usr/lib/shim/mmx64.efi $W/iso/EFI/boot/mmx64.efi
# The UEFI partition holds its own little grub.cfg that finds the ISO by its contents.
E=$W/efi.img; : > $E; truncate -s 8M $E; mkfs.vfat -n ORLITHENEFI $E >/dev/null
printf 'search --set=root --file /live/filesystem.squashfs\nset prefix=($root)/boot/grub\nconfigfile $prefix/grub.cfg\n' > $W/efi-grub.cfg
mmd -i $E ::/EFI ::/EFI/boot ::/boot ::/boot/grub
mcopy -i $E $W/iso/EFI/boot/*.efi ::/EFI/boot/; mcopy -i $E $W/efi-grub.cfg ::/boot/grub/grub.cfg
xorriso -as mkisofs -r -V ORLITHEN_OS -o "$ISO" \
  --grub2-mbr /usr/lib/grub/i386-pc/boot_hybrid.img --protective-msdos-label \
  -partition_offset 16 --mbr-force-bootable \
  -append_partition 2 28732ac11ff8d211ba4b00a0c93ec93b $E -appended_part_as_gpt -iso_mbr_part_type a2a0d0ebe5b9334487c068b6b72699c7 \
  -c /boot.catalog -b /boot/grub/i386-pc/eltorito.img -no-emul-boot -boot-load-size 4 -boot-info-table --grub2-boot-info \
  -eltorito-alt-boot -e '--interval:appended_partition_2:::' -no-emul-boot \
  $W/iso 2>&1 | tail -2
ls -l "$ISO"
