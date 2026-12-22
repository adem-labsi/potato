#!/usr/bin/env bash
# encode.sh: master and share encodes, on the GPU (NVENC) when it works, otherwise x264.
#
#   encode.sh IN OUT.mp4 [--fps 25] [--audio mix.wav] [--share] [--prores] [--crf 18] [--cpu] [--start N]
#
#   IN       a frame pattern (frames/%04d.png, add --start N if the first frame isn't 0) or a video file
#   --fps    frame rate of a frame pattern (default 25); for a video, only given to change its rate
#   --audio  muxed as AAC 320 kb/s; the picture decides the length (-shortest), so make the mix as long
#   --share  small copy for WhatsApp/e-mail: 1280x720, about 2-3 MB per minute of video
#   --prores ProRes 4444 with alpha into a .mov (titles and overlays to composite later)
#   --cpu    force x264 even when NVENC is available
# Masters are H.264 High, yuv420p, BT.709 (RGB frames are converted with the BT.709 matrix, so brand colours
# stay exact), +faststart. Wrap a whole-film encode in gpu-run.
set -euo pipefail
in=${1:?usage: encode.sh IN OUT [--fps F] [--audio WAV] [--share] [--prores] [--crf N] [--cpu] [--start N]}
out=${2:?give an output file}
shift 2
fps="" audio="" share=0 prores=0 crf=18 cpu=0 start=""
while [ $# -gt 0 ]; do
	case $1 in
	--fps) fps=$2; shift 2 ;;
	--audio) audio=$2; shift 2 ;;
	--share) share=1; shift ;;
	--prores) prores=1; shift ;;
	--crf) crf=$2; shift 2 ;;
	--cpu) cpu=1; shift ;;
	--start) start=$2; shift 2 ;;
	*) echo "encode.sh: unknown option $1" >&2; exit 2 ;;
	esac
done
mkdir -p "$(dirname "$out")"

# Where the colours come from: RGB (frames, RGB video) is converted with the BT.709 matrix; YUV video tagged
# BT.709, or untagged (HD material almost always is BT.709), is passed through without a matrix change.
pattern=0
case $in in *%*) pattern=1 ;; esac
matrix=""
if [ $pattern = 1 ]; then
	src=(-framerate "${fps:-25}" ${start:+-start_number "$start"} -i "$in")
	matrix=":out_color_matrix=bt709:out_range=tv"
else
	src=(-i "$in")
	pix=$(ffprobe -v error -select_streams v:0 -show_entries stream=pix_fmt -of csv=p=0 "$in" | head -1)
	case $pix in rgb* | bgr* | gbr* | argb* | abgr* | rgba* | bgra* | pal8 | ya* | gray*) matrix=":out_color_matrix=bt709:out_range=tv" ;; esac
fi
rate=()
[ -n "$fps" ] && rate=(-r "$fps")
[ $pattern = 1 ] && rate=(-r "${fps:-25}")
tags=(-colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv)

if [ $prores = 1 ]; then
	exec ffmpeg -hide_banner -y "${src[@]}" -vf "scale=flags=lanczos${matrix},format=yuva444p10le" \
		-c:v prores_ks -profile:v 4444 -alpha_bits 16 -vendor apl0 "${tags[@]}" "${rate[@]}" -an "$out"
fi

# the colour conversion happens in the first scale, straight into yuv420p (then padding works in YUV)
abr=320k
vf="scale=flags=lanczos${matrix},format=yuv420p"
if [ $share = 1 ]; then
	vf="scale=1280:720:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos${matrix},format=yuv420p,pad=1280:720:(ow-iw)/2:(oh-ih)/2"
	abr=128k
	crf=$((crf + 8))
fi
aud=()
if [ -n "$audio" ]; then
	aud=(-i "$audio" -map 0:v:0 -map 1:a:0 -c:a aac -b:a "$abr" -ar 48000 -shortest)
elif [ $pattern = 0 ]; then
	aud=(-map 0:v:0 -map "0:a?" -c:a aac -b:a "$abr")
fi

nvenc=0
if [ $cpu = 0 ] && ffmpeg -hide_banner -v error -f lavfi -i color=black:s=256x256:d=0.1 -c:v h264_nvenc -f null - 2>/dev/null; then
	nvenc=1
fi
if [ $nvenc = 1 ]; then
	v=(-c:v h264_nvenc -preset p6 -tune hq -rc vbr -cq "$crf" -b:v 0 -profile:v high -bf 3 -spatial-aq 1)
	echo "encode.sh: NVENC (GPU), cq $crf" >&2
else
	v=(-c:v libx264 -preset slow -crf "$crf" -profile:v high)
	echo "encode.sh: x264 (CPU), crf $crf" >&2
fi
ffmpeg -hide_banner -y "${src[@]}" "${aud[@]}" -vf "$vf" "${v[@]}" "${tags[@]}" -movflags +faststart "${rate[@]}" "$out"
ls -la "$out"
