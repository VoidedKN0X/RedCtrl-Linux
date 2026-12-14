#!/bin/sh
# Makes the mock's synthetic pictures and a 10 s HLS video with sound (test pattern and a tone).
set -eu
D=${1:-$(dirname "$0")/media}
python3 -I "$(dirname "$0")/make_media.py" "$D"
mkdir -p "$D/hls"
ffmpeg -loglevel error -y -f lavfi -i testsrc2=size=1280x720:rate=30 -f lavfi -i sine=frequency=440:sample_rate=48000 -t 10 \
  -c:v libx264 -profile:v main -pix_fmt yuv420p -g 60 -c:a aac -b:a 96k -f hls -hls_time 4 -hls_list_size 0 \
  -hls_segment_filename "$D/hls/seg%03d.ts" "$D/hls/master.m3u8"
ls "$D" "$D/hls"
