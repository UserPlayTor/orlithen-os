#!/bin/bash
# run a command inside the root: chroot.sh DIR cmd...
R=$1; shift
for m in proc sys dev dev/pts; do mountpoint -q $R/$m || mount --bind /$m $R/$m; done
env -i HOME=/root PATH=/usr/sbin:/usr/bin:/sbin:/bin TERM=dumb LC_ALL=C.UTF-8 DEBIAN_FRONTEND=noninteractive chroot $R "$@"; rc=$?
for m in dev/pts dev sys proc; do umount -l $R/$m; done
exit $rc
