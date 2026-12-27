#!/bin/sh
# all.sh ANIM.. : bakes each distinct picture of these animations into out2 (what is missing), copies the repeats
cd ~/.cache/robinhood-rs/remake/marian; export PAD=40; mkdir -p out2; rm -f tmp/same.txt
for a in "$@"; do ./v.sh same.py $a >> tmp/same.txt; done
j=$(awk '{print $2}' tmp/same.txt | awk '!s[$0]++' | while read f; do [ -f out2/$(echo $f|tr : _).png ] || echo $f; done)
[ -n "$j" ] && ./bl.sh out2 $j 2>&1 | grep --line-buffered -E 'rror|line|^[0-9]+:'
awk '$1!=$2' tmp/same.txt | tr : _ | while read f g; do cp out2/$g.png out2/$f.png; done; echo done
