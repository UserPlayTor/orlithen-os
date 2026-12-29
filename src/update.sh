#!/bin/bash
# Updates Orlithen OS to @VERSION@. Works without internet. Run it with: bash FILE
V=@VERSION@ SUM=@SUM@
fail(){ echo; echo "$1"; [ -t 0 ] && read -rp "Press Enter to close. " _; exit 1; }
ME=$(realpath "$0")
grep -q '^ID=orlithen' /etc/os-release 2>/dev/null || fail "This only works in Orlithen OS."
if [ "$(id -u)" != 0 ]; then echo "Updating Orlithen OS to $V. It asks for your password first."; exec sudo bash "$ME"; fi
have=$(. /etc/os-release; echo "$VERSION_ID")
W=$(mktemp -d /var/tmp/orlithen-update.XXXXXX); trap 'rm -rf "$W"' EXIT
N=$(awk '/^__FILES__$/{print NR+1; exit}' "$ME")
tail -n +"$N" "$ME" > "$W/f.tar"
[ "$(sha256sum "$W/f.tar" | cut -d' ' -f1)" = "$SUM" ] || fail "This update file is damaged. Copy or download it again."
mkdir "$W/d"; tar -C "$W/d" -xf "$W/f.tar"; rm "$W/f.tar"; chmod 755 "$W" "$W/d"
todo=()
for f in "$W"/d/*.deb; do
  p=$(dpkg-deb -f "$f" Package); new=$(dpkg-deb -f "$f" Version)
  old=$(dpkg-query -W -f='${db:Status-Abbrev}|${Version}' "$p" 2>/dev/null); case $old in ii*) old=${old#*|} ;; *) old= ;; esac
  # Leave anything that is already this new alone.
  [ -n "$old" ] && dpkg --compare-versions "$old" ge "$new" || todo+=("$f")
done
if [ ${#todo[@]} -gt 0 ]; then
  echo "Installing..."
  # dpkg itself, because every part is in this file and apt would look for the internet.
  DEBIAN_FRONTEND=noninteractive dpkg -i --force-confdef --force-confold "${todo[@]}" > /var/log/orlithen-update.log 2>&1
  for f in "${todo[@]}"; do
    [ "$(dpkg-query -W -f='${db:Status-Abbrev}|${Version}' "$(dpkg-deb -f "$f" Package)" 2>/dev/null)" = "ii |$(dpkg-deb -f "$f" Version)" ] || bad="${bad:-} $(dpkg-deb -f "$f" Package)"
  done
  [ -z "${bad:-}" ] || fail "These parts didn't install:$bad. Details are in /var/log/orlithen-update.log"
fi
# Helper parts belong to the apps that need them, so they don't show up as apps of their own.
for f in "${todo[@]}"; do case $(dpkg-deb -f "$f" Package) in gamemode|mangohud|power-profiles-daemon|mesa-utils|orlithen-*) ;; *) apt-mark auto "$(dpkg-deb -f "$f" Package)" >/dev/null ;; esac; done
groupadd -rf gamemode
u=${SUDO_USER:-}; [ -n "$u" ] && [ "$u" != root ] && usermod -aG gamemode "$u"
if dpkg --compare-versions "$have" lt "$V"; then
  sed -i "s/^DISTRIB_RELEASE=.*/DISTRIB_RELEASE=$V/; s/^DISTRIB_DESCRIPTION=.*/DISTRIB_DESCRIPTION=\"Orlithen OS $V\"/" /etc/lsb-release
  printf 'Orlithen OS %s \\n \\l\n\n' "$V" > /etc/issue; echo "Orlithen OS $V" > /etc/issue.net
fi
B=/usr/share/orlithen/base-packages
[ -f $B ] && { cat $B; for p in gamemode mangohud power-profiles-daemon mesa-utils orlithen-play; do echo $p; done; } | sort -u > "$W/b" && cat "$W/b" > $B
echo; echo "Done! This is now $(. /etc/os-release; echo "$PRETTY_NAME"). Restart to finish."
[ -t 0 ] && read -rp "Press Enter to close. " _
exit 0
__FILES__
