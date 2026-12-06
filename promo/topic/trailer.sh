#!/bin/sh
# Builds the Microsoft Store trailer (1920x1080 MP4) and its PNG thumbnail from the three square loops.
set -e
cd "$(dirname "$0")/out"
pad() { ffmpeg -y -loglevel error -i "$1.mp4" -vf "pad=1920:1080:420:0:color=$2,fps=20" -c:v libx264 -pix_fmt yuv420p -crf 18 "tmp-$1.mp4"; }
pad 1-document 0xEDE3D3
pad 2-chat 0x171411
pad 3-search 0xFFE3D3
printf "file 'tmp-1-document.mp4'\nfile 'tmp-2-chat.mp4'\nfile 'tmp-3-search.mp4'\n" > list.txt
ffmpeg -y -loglevel error -f concat -safe 0 -i list.txt -c copy -movflags +faststart store-trailer-1920x1080.mp4
ffmpeg -y -loglevel error -i 1-document-still.png -vf "pad=1920:1080:420:0:color=0xEDE3D3" store-trailer-thumb-1920x1080.png
rm tmp-*.mp4 list.txt
