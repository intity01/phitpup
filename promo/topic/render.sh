#!/bin/sh
# Usage: ./render.sh <scene.html> <name> <still-frame>
# Renders the scene frame by frame with headless Edge, then builds MP4, GIF and a still PNG in out/.
set -e
cd "$(dirname "$0")"
SCENE=${1:-scene.html}; NAME=${2:-1-document}; STILL=${3:-76}
EDGE="/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"
DIR="$(cygpath -w "$PWD")"; URL="file:///$(echo "$DIR" | tr '\' '/')/$SCENE"
FPS=20; FRAMES=128; F="frames-$NAME"
rm -rf "$F" && mkdir -p "$F" out
i=0
while [ $i -lt $FRAMES ]; do
  t=$(awk "BEGIN{printf \"%.3f\", $i/$FPS}"); n=$(printf "%04d" $i)
  "$EDGE" --headless=new --disable-gpu --hide-scrollbars --window-size=1080,1080 --virtual-time-budget=1500 \
    --screenshot="$(cygpath -m "$PWD")/$F/f$n.png" "$URL#$t" 2>/dev/null
  i=$((i+1))
done
ffmpeg -y -loglevel error -framerate $FPS -i "$F/f%04d.png" -c:v libx264 -pix_fmt yuv420p -crf 18 -movflags +faststart "out/$NAME.mp4"
ffmpeg -y -loglevel error -framerate $FPS -i "$F/f%04d.png" -vf "scale=720:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=64[p];[b][p]paletteuse=dither=none" -loop 0 "out/$NAME.gif"
cp "$F/f$(printf %04d $STILL).png" "out/$NAME-still.png"
