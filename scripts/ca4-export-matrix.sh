#!/usr/bin/env bash
# CA-4 seeded exploratory export matrix for the native CLI release build.
#
# Usage:
#   scripts/ca4-export-matrix.sh [--seed N] [--random COUNT] [--keep] [--root DIR]
#
# Reproduction: the same --seed and --random COUNT produce the same case list
# (awk srand/rand is deterministic for a given awk). Each result line names the
# case; re-run one case with --only REGEX (for example --only '^r-007$').
#
# Environment:
#   RENDERER   path to renderer.exe (default: target/release/renderer.exe)
#   FFMPEG_SRC directory holding ffmpeg.exe and ffprobe.exe to copy into the
#              isolated LOCALAPPDATA (required; the owner's store is never used)
#
# Isolation: every run gets a uniquely named root under TEMP holding its own
# LOCALAPPDATA, TEMP and output directory. Child processes receive those
# variables only. The root is removed on exit unless --keep is given. Chart
# fixtures are read-only references under TestingSuite/ and are never written.
set -u

SEED=1
RANDOM_CASES=12
KEEP=0
ROOT=""
ONLY=""
while [ $# -gt 0 ]; do
  case "$1" in
    --seed) SEED="$2"; shift 2 ;;
    --random) RANDOM_CASES="$2"; shift 2 ;;
    --keep) KEEP=1; shift ;;
    --root) ROOT="$2"; shift 2 ;;
    --only) ONLY="$2"; shift 2 ;;  # extended regex matched against case names
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$SCRIPT_DIR/.." && pwd)"
RENDERER="${RENDERER:-$REPO/target/release/renderer.exe}"
FFMPEG_SRC="${FFMPEG_SRC:?set FFMPEG_SRC to a directory containing ffmpeg.exe and ffprobe.exe}"
TS="$REPO/TestingSuite"
ENGINE="$TS/Next Sekai Engine/engine/Next Sekai Engine.zip"
SKIN="$TS/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp"
LEVEL="$TS/Next Sekai Engine/levels/ABM - DISPLAYHOLIC/DISPLAYAHOLIC.json.gz"
MUSIC="$TS/Next Sekai Engine/levels/ABM - DISPLAYHOLIC/DISPLAYHOLIC AUDIO.mp3"

if [ -z "$ROOT" ]; then
  ROOT="${TEMP:-/tmp}/sono-ca4-s${SEED}-$$-$(date +%s)"
fi
mkdir -p "$ROOT/LOCALAPPDATA/Sono-Renderer/dependencies/ffmpeg/8.1" "$ROOT/TEMP" "$ROOT/out"
cp "$FFMPEG_SRC/ffmpeg.exe" "$FFMPEG_SRC/ffprobe.exe" "$ROOT/LOCALAPPDATA/Sono-Renderer/dependencies/ffmpeg/8.1/"

cleanup() {
  if [ "$KEEP" -eq 0 ]; then
    # Only the run root created above is removed.
    case "$ROOT" in *sono-ca4-*) rm -rf "$ROOT" ;; esac
  else
    echo "kept diagnostics: $ROOT"
  fi
}
trap cleanup EXIT

FFPROBE="$ROOT/LOCALAPPDATA/Sono-Renderer/dependencies/ffmpeg/8.1/ffprobe.exe"
FFMPEG="$ROOT/LOCALAPPDATA/Sono-Renderer/dependencies/ffmpeg/8.1/ffmpeg.exe"

# Build the case list. Each case: NAME|EXPECT|ARGS(tab-separated)
# EXPECT: ok = must export; fail = must fail cleanly; any = either, with the
# clean-failure or valid-output invariant checked.
declare -a CASES=()
add() { CASES+=("$1"); }

# Boundary matrix (fixed).
add "b-odd-res|any|--width	321	--height	181	--fps	12	--duration	1"
add "b-tiny-res|any|--width	2	--height	2	--fps	12	--duration	1"
add "b-one-px|any|--width	1	--height	1	--fps	12	--duration	1"
add "b-zero-width|fail|--width	0	--height	180	--duration	1"
add "b-fps-1|ok|--width	320	--height	180	--fps	1	--duration	2"
add "b-fps-120|ok|--width	320	--height	180	--fps	120	--duration	0.5"
add "b-fps-0|fail|--width	320	--height	180	--fps	0	--duration	1"
add "b-start-past-end|any|--width	320	--height	180	--start-time	99999	--duration	1"
add "b-duration-zero|any|--width	320	--height	180	--duration	0"
add "b-speed-0.5|ok|--width	320	--height	180	--duration	1	--playback-speed	0.5	--audio-speed-mode	pitch-shift"
add "b-speed-2-preserve|ok|--width	320	--height	180	--duration	1	--playback-speed	2	--audio-speed-mode	preserve-pitch"
add "b-speed-2-mute|ok|--width	320	--height	180	--duration	1	--playback-speed	2	--audio-speed-mode	mute"
add "b-speed-0-bad|fail|--width	320	--height	180	--duration	1	--playback-speed	0"
add "b-cpu|ok|--width	320	--height	180	--duration	1	--backend	cpu"
add "b-wm-none|ok|--width	320	--height	180	--duration	1	--watermark-mode	none"
add "b-wm-custom-only|any|--width	320	--height	180	--duration	1	--watermark-mode	custom_only"
add "b-vm-sono-gcc|ok|--width	320	--height	180	--duration	1	--vm	sono-gcc"
add "b-missing-level|fail|--level	$ROOT/does-not-exist.json.gz"
add "b-missing-music|fail|--music	$ROOT/does-not-exist.mp3"

# Invalid-input and failure-injection fixtures, created under the run root so
# the TestingSuite references are never modified.
FIX="$ROOT/fixtures"
mkdir -p "$FIX"
head -c 1500 "$LEVEL" > "$FIX/truncated.json.gz"
printf 'this is not gzip' > "$FIX/corrupt.json.gz"
: > "$FIX/empty.json.gz"
head -c 100000 "$MUSIC" > "$FIX/truncated.mp3"
printf 'garbage' > "$FIX/corrupt.mp3"
add "f-truncated-level|fail|--level	@FIX@/truncated.json.gz"
add "f-corrupt-level|fail|--level	@FIX@/corrupt.json.gz"
add "f-empty-level|fail|--level	@FIX@/empty.json.gz"
add "f-truncated-music|any|--music	@FIX@/truncated.mp3"
add "f-corrupt-music|fail|--music	@FIX@/corrupt.mp3"
mkdir -p "$ROOT/out/ünïcode 名前"
LONGNAME=$(printf 'l%.0s' $(seq 1 180))
add "f-output-dir-missing|any|--out	@ROOT@/no-such-dir/x.mp4"
add "f-unicode-output|ok|--out	@ROOT@/out/ünïcode 名前/clip.mp4	--width	320	--height	180	--duration	0.5"
add "f-long-output-name|any|--out	@ROOT@/out/$LONGNAME.mp4	--width	320	--height	180	--duration	0.5"
add "f-unicode-level-path|fail|--level	@FIX@/無効/missing.json.gz"

# Seeded random matrix. awk generates the same sequence for the same seed.
# Every value is drawn from a bounded, meaningful set (no meaningless noise).
if [ "$RANDOM_CASES" -gt 0 ]; then
  while IFS= read -r line; do add "$line"; done < <(awk -v seed="$SEED" -v n="$RANDOM_CASES" '
    function pick(s,   k, a) { k = split(s, a, ","); return a[int(rand()*k)+1] }
    BEGIN {
      srand(seed)
      for (i = 1; i <= n; i++) {
        w = pick("2,15,16,99,256,321,640,1280,1366")
        h = pick("2,9,16,90,144,181,360,720")
        fps = pick("1,5,12,24,30,59,60")
        st = pick("0,0,0.5,1.25,9999")
        du = pick("0.25,0.5,1,2")
        sp = pick("0.5,0.75,1,1.5,2")
        am = pick("preserve-pitch,pitch-shift,mute")
        be = pick("cpu,wgpu")
        wm = pick("default,none,custom_only")
        printf "r-%03d|any|--width\t%s\t--height\t%s\t--fps\t%s\t--start-time\t%s\t--duration\t%s\t--playback-speed\t%s\t--audio-speed-mode\t%s\t--backend\t%s\t--watermark-mode\t%s\n", i, w, h, fps, st, du, sp, am, be, wm
      }
    }')
fi

probe() { # file -> prints w h nb_frames duration audio_streams
  "$FFPROBE" -v error -select_streams v:0 -count_frames \
    -show_entries stream=width,height,nb_read_frames -of csv=p=0 "$1" 2>/dev/null | tr ',' ' '
  "$FFPROBE" -v error -show_entries format=duration -of csv=p=0 "$1" 2>/dev/null
  "$FFPROBE" -v error -select_streams a -show_entries stream=codec_type -of csv=p=0 "$1" 2>/dev/null | wc -l | tr -d ' '
}

PASS=0; FAIL=0; BAD=0
echo "seed=$SEED random=$RANDOM_CASES root=$ROOT renderer=$RENDERER"
idx=0
for spec in "${CASES[@]}"; do
  idx=$((idx+1))
  name="${spec%%|*}"; rest="${spec#*|}"; expect="${rest%%|*}"; argstr="${rest#*|}"
  if [ -n "$ONLY" ] && ! [[ "$name" =~ $ONLY ]]; then continue; fi
  out="$ROOT/out/$name.mp4"
  out_override=""
  IFS=$'\t' read -r -a argv <<< "$argstr"
  for ((i=0; i<${#argv[@]}; i++)); do argv[$i]="${argv[$i]//@FIX@/$FIX}"; argv[$i]="${argv[$i]//@ROOT@/$ROOT}"; done
  level="$LEVEL"; music="$MUSIC"
  extra=()
  rm -f "$out"
  for ((i=0; i<${#argv[@]}; i++)); do
    case "${argv[$i]}" in
      --level) level="${argv[$((i+1))]}"; i=$((i+1)) ;;
      --music) music="${argv[$((i+1))]}"; i=$((i+1)) ;;
      --out) out_override="${argv[$((i+1))]}"; i=$((i+1)) ;;
      "") ;;
      *) extra+=("${argv[$i]}") ;;
    esac
  done
  # Defaults apply only to flags the case does not set (clap rejects repeats).
  defaults=(--width 320 --height 180 --fps 12 --duration 1 --video-crf 30 --video-preset ultrafast)
  for ((i=0; i<${#defaults[@]}; i+=2)); do
    present=0
    for a in "${extra[@]}"; do [ "$a" = "${defaults[$i]}" ] && present=1; done
    [ "$present" -eq 0 ] && extra+=("${defaults[$i]}" "${defaults[$((i+1))]}")
  done

  [ -n "$out_override" ] && out="$out_override" && rm -f "$out"
  log="$ROOT/out/$name.log"
  before_tmp=$(ls -A "$ROOT/TEMP" | wc -l)
  start=$(date +%s)
  (
    cd "$ROOT/out" && \
    LOCALAPPDATA="$ROOT/LOCALAPPDATA" TEMP="$ROOT/TEMP" TMP="$ROOT/TEMP" \
    timeout 300 "$RENDERER" render-video "$ENGINE" "$SKIN" "$level" "$music" "$out" \
      "${extra[@]}" > "$log" 2>&1
  )
  code=$?
  secs=$(( $(date +%s) - start ))
  leftover=$(ls -A "$ROOT/TEMP" | wc -l)
  verdict="PASS"; notes=""
  if [ "$code" -eq 124 ]; then verdict="FAIL"; notes="hang: killed by timeout"; fi
  if [ "$code" -ne 0 ] && [ -f "$out" ]; then verdict="FAIL"; notes="$notes partial output left"; fi
  if [ "$code" -ne 0 ] && [ "$code" -ne 124 ] && [ "$(wc -c < "$log")" -lt 1 ]; then verdict="FAIL"; notes="$notes no error text"; fi
  if [ "$code" -eq 0 ]; then
    if [ "$expect" = "fail" ]; then verdict="BAD"; notes="expected failure, exported"; fi
    if [ ! -s "$out" ]; then verdict="FAIL"; notes="$notes exit 0 without output"; fi
    if [ -s "$out" ]; then
      read -r w h nb dur aud <<< "$(probe "$out" | tr '\n' ' ')"
      req_w=$(echo "$argstr" | awk -F'\t' '{for(i=1;i<NF;i++) if($i=="--width") print $(i+1)}')
      req_h=$(echo "$argstr" | awk -F'\t' '{for(i=1;i<NF;i++) if($i=="--height") print $(i+1)}')
      req_w=${req_w:-320}; req_h=${req_h:-180}
      if [ "$w" != "$req_w" ] || [ "$h" != "$req_h" ]; then verdict="FAIL"; notes="$notes size ${w}x${h} != ${req_w}x${req_h}"; fi
      if [ -z "$nb" ] || [ "$nb" = "N/A" ] || [ "$nb" -le 0 ] 2>/dev/null; then verdict="FAIL"; notes="$notes no frames"; fi
      # Blank-output check: blackdetect over the whole clip (black = luma < 2%).
      black=$("$FFMPEG" -hide_banner -nostats -i "$out" -vf "blackdetect=d=0.05:pic_th=0.98" -an -f null - 2>&1 \
        | grep -o "black_duration:[0-9.]*" | awk -F: '{s+=$2} END{printf "%.3f", s+0}')
      if awk -v b="$black" -v d="${dur:-0}" 'BEGIN{exit !(d > 0 && b >= 0.95*d)}'; then
        verdict="FAIL"; notes="$notes blank-output(black=$black)"
      fi
      notes="$notes frames=$nb dur=$dur audio_streams=$aud black=$black"
    fi
  else
    if [ "$expect" = "ok" ]; then verdict="FAIL"; notes="$notes expected export, exit $code"; fi
    notes="$notes exit=$code"
  fi
  if [ "$leftover" -ne "$before_tmp" ]; then notes="$notes temp-residue:$leftover"; [ "$verdict" = "PASS" ] && verdict="FAIL"; fi
  case "$verdict" in PASS) PASS=$((PASS+1)) ;; FAIL) FAIL=$((FAIL+1)) ;; BAD) BAD=$((BAD+1)) ;; esac
  printf "%s %s [%s] %ss %s  args: %s\n" "$verdict" "$name" "$expect" "$secs" "$notes" "$argstr"
done
echo "SUMMARY seed=$SEED pass=$PASS fail=$FAIL unexpected_success=$BAD"
[ "$FAIL" -eq 0 ] && [ "$BAD" -eq 0 ]
