#!/bin/sh
# Records the phone's screen for 30 seconds while the app runs, then lists the frames in which
# the text band at the top is darker than in the frames on both sides of it, and saves the first
# five of them as PNGs. Needs adb, ffmpeg and ffprobe on PATH, one device connected, the app in front.
# $1: a name for the recording (default "run").
set -e
export MSYS_NO_PATHCONV=1 # Git Bash on Windows: leave /sdcard paths alone
NAME=${1:-run}

adb shell screenrecord --time-limit 30 --bit-rate 12000000 /sdcard/mali-tile-bug.mp4
adb pull /sdcard/mali-tile-bug.mp4 "$NAME.mp4" > /dev/null
adb shell rm /sdcard/mali-tile-bug.mp4

SIZE=$(ffprobe -v error -select_streams v -show_entries stream=width,height -of csv=p=0 "$NAME.mp4")
WIDTH=${SIZE%,*}
HEIGHT=${SIZE#*,}
# The text: the middle 42% of the width and the top 11% of the height. One line's boxes darken
# this band by tens of levels; over the whole frame they would move the mean by about one.
CROP_WIDTH=$((WIDTH * 42 / 100))
CROP_HEIGHT=$((HEIGHT * 11 / 100))
CROP_X=$(((WIDTH - CROP_WIDTH) / 2))
ffmpeg -v error -i "$NAME.mp4" \
    -vf "crop=$CROP_WIDTH:$CROP_HEIGHT:$CROP_X:0,signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=$NAME.txt" \
    -f null - 2> /dev/null

grep YAVG "$NAME.txt" | sed 's/.*=//' > "$NAME.values"
awk '{ v[NR] = $1 }
    END {
        for (i = 2; i < NR; i++) {
            m = v[i - 1] < v[i + 1] ? v[i - 1] : v[i + 1]
            if (v[i] < m - 3) print i - 1, v[i], m
        }
    }' "$NAME.values" > "$NAME.dark"

while read -r FRAME VALUE AROUND; do
    echo "frame $FRAME: the text band at $VALUE, $AROUND in the frames beside it"
done < "$NAME.dark"
head -n 5 "$NAME.dark" | while read -r FRAME VALUE AROUND; do
    ffmpeg -v error -y -i "$NAME.mp4" -vf "select=eq(n\,$FRAME)" -frames:v 1 "$NAME-frame-$FRAME.png"
done
echo "$NAME: $(wc -l < "$NAME.values" | tr -d ' ') frames, $(wc -l < "$NAME.dark" | tr -d ' ') dark"
