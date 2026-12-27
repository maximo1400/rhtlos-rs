# finish_fig.sh FOLDER: paints every kept pose and packs
D=$1;R=$D/..;B="nice $R/blender/bin/python";export PYTHONPATH=$D DROP=$(cat $D/drop.txt) JOBS=${JOBS:-5};cd ~/.t3/worktrees/RobinHood/remake-map
$B $R/people/paint.py $D $($B $R/people/unique.py $D) >$D/paint.log 2>&1;$B $R/people/pack_fig.py $D >$D/pack.log 2>&1;tail -1 $D/pack.log
