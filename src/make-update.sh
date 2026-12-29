#!/bin/bash
# make-update.sh DEBS_FOLDER VERSION OUT.run : one file that updates an installed Orlithen OS without internet.
set -e
D=$(realpath "$1"); V=$2; O=$3; T=$(mktemp)
tar -C "$D" -cf $T .
{ sed "s/@VERSION@/$V/; s/@SUM@/$(sha256sum $T | cut -d' ' -f1)/" "$(dirname "$0")/update.sh"; cat $T; } > "$O"; rm $T; chmod +x "$O"
