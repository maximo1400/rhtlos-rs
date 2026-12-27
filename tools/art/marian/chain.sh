#!/bin/sh
cd ~/.cache/robinhood-rs/remake/marian
while pgrep -f 'marian/arms.py' >/dev/null; do sleep 5; done
./run.sh arms.py 12,11 > arms2.log 2>&1
./run.sh finish.py > finish.log 2>&1
./all.sh 3 6 10 0 2 4 1 5 8 9 11 12 7 134 > all.log 2>&1; echo done >> all.log
