# final.sh POSES LISTFILE PAD : final bakes into out2, those already there are kept; TH threads
T=/home/max/.cache/robinhood-rs/remake/robintown;cd ~/.t3/worktrees/RobinHood/remake-map;export TMPDIR=~/.cache/robinhood-rs/remake/tmp
L=();for f in $(cat $T/$2);do [ -s $T/out2/${f/:/_}.png ] || L+=($f);done;[ ${#L[@]} = 0 ] && exit
PAD=${3:-40} THREADS=${TH:-1} nice -n 19 ~/.cache/robinhood-rs/remake/blender/bin/python $T/bake.py $T/$1 $T/out2 "${L[@]}"
