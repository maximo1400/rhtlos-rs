#!/bin/sh
# t.sh FRAMES DIRS ZOOM [fine] : try the calibration poses (or POSES=)
cd ~/.cache/robinhood-rs/remake/marian; PAD=40 POSES=${POSES:-cal.npz} ./bl.sh try $(echo $1|tr , ' ') 2>&1 | grep -E 'rror|line|^[0-9]+:' ; ./v.sh cmp.py $PWD/try $PWD/tmp/c.png $1 $2 $3 $4; ./v.sh check.py $PWD/try $1 > tmp/check.txt; head -$(echo $1|tr , '\n'|wc -l) tmp/check.txt
