#!/bin/sh
# Renders the 8 Microsoft Store screenshots (1920x1080) from store-shots.html into store-upload/screenshots/.
set -e
cd "$(dirname "$0")"
EDGE="/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"
HERE="$(cygpath -m "$PWD")"; OUT="$(cygpath -m "$PWD/../../store-upload/screenshots")"
mkdir -p "$OUT"
for pair in 1:wrong-layout 2:slips 3:you-decide 4:privacy; do
  n=${pair%%:*}; name=${pair#*:}
  for lang in th en; do
    "$EDGE" --headless=new --disable-gpu --hide-scrollbars --window-size=1920,1080 --virtual-time-budget=2000 \
      --screenshot="$OUT/$lang-$n-$name.png" "file:///$HERE/store-shots.html#$lang-$n" 2>/dev/null
  done
done
ls "$OUT"
