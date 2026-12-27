#!/bin/sh
# sheets.sh : all comparison sheets, original above, figure below
cd ~/.cache/robinhood-rs/remake/marian; export PAD=40; O=$PWD/out2; c(){ ./v.sh cmp.py $O $PWD/$@; }
c sheet_stand_a.png 3:0 8,7,6,5,4,3,2,1 6 fine; c sheet_stand_b.png 3:0 0,15,14,13,12,11,10,9 6 fine
c sheet_walk.png 6:0,6:3,6:7,6:10,6:13,6:17 8,4,0,12,6,10 4
W=100 H=70 c sheet_run.png 10:0,10:3,10:6,10:9,10:12,10:14 8,4,0,12,6,10 3
c sheet_idle.png 0:0,0:2,1:3,2:0,2:1,4:1,3:2 8,4,0,12,6,10 4
W=100 H=70 c sheet_turns.png 5:1,8:0,9:0,9:3,11:0,11:2,12:1,12:3,12:5,134:0 8,4,0,12,6,10 3
c sheet_gamesize.png 3:0,6:3,6:13 8,7,6,5,4,3,2,1,0,15,14,13,12,11,10,9 1
