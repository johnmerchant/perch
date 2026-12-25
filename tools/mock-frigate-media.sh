#!/usr/bin/env bash
set -euo pipefail
dir=${1:?usage: $0 DIR}
ff=(ffmpeg -hide_banner -loglevel error -y)
declare -A pattern=(
    [front_door]="smptehdbars=size=1280x720:rate=15"
    [driveway]="testsrc2=size=1280x720:rate=15"
    [backyard]="pal100bars=size=1280x720:rate=15"
)
h264=(-c:v libx264 -preset veryfast -tune zerolatency -profile:v high -level 3.1 -pix_fmt yuv420p -g 15 -keyint_min 15 -sc_threshold 0)
for cam in "${!pattern[@]}"; do
    out=$dir/$cam
    mkdir -p "$out/hls"
    src=(-f lavfi -i "${pattern[$cam]}")
    a_fragment_per_frame_as_go2rtc_sends=(-movflags frag_every_frame+empty_moov+default_base_moof)
    "${ff[@]}" "${src[@]}" -t 600 "${h264[@]}" -b:v 600k "${a_fragment_per_frame_as_go2rtc_sends[@]}" "$out/live.mp4"
    "${ff[@]}" "${src[@]}" -t 600 -vf scale=640:360 "${h264[@]}" -b:v 200k "${a_fragment_per_frame_as_go2rtc_sends[@]}" "$out/sub.mp4"
    "${ff[@]}" "${src[@]}" -t 60 "${h264[@]}" -b:v 800k -movflags +faststart "$out/clip.mp4"
    "${ff[@]}" -i "$out/clip.mp4" -c copy -f hls -hls_time 6 -hls_list_size 0 \
        -hls_segment_filename "$out/hls/seg%d.ts" "$out/hls/index.m3u8"
    "${ff[@]}" "${src[@]}" -frames:v 1 "$out/latest.jpg"
    "${ff[@]}" "${src[@]}" -frames:v 1 -c:v libwebp "$out/latest.webp"
    "${ff[@]}" "${src[@]}" -frames:v 1 "$out/snapshot.jpg"
    "${ff[@]}" "${src[@]}" -frames:v 1 -vf scale=320:180 -c:v libwebp "$out/thumb.webp"
    mkdir -p "$out/still"
    declare -A health_watch_still=(
        [day]="null"
        [infrared]="hue=s=0,eq=contrast=0.8:brightness=0.05"
        [moved]="scroll=hpos=0.12:vpos=0.08"
        [black]="eq=brightness=-1:contrast=0,hue=s=0"
        [covered]="boxblur=100:3,eq=contrast=0.05:brightness=-0.1"
    )
    for kind in "${!health_watch_still[@]}"; do
        "${ff[@]}" "${src[@]}" -frames:v 1 -vf "${health_watch_still[$kind]}" -q:v 4 "$out/still/$kind.jpg"
        "${ff[@]}" "${src[@]}" -frames:v 1 -vf "${health_watch_still[$kind]},scale=-2:108" -q:v 6 "$out/still/$kind-small.jpg"
    done
done
echo "Mock media in $dir"
