# all kept poses: arms again (each also tries its neighbours' arms), then heads, paint, pack
D=$(dirname $(realpath $0));R=$D/..;B="nice -n 15 $R/blender/bin/python";export JOBS=5 PYTHONPATH=$D DROP=$(cat $D/drop.txt);cd ~/.t3/worktrees/RobinHood/remake-map
until ! pgrep -f remake/merry2.sh >/dev/null;do sleep 5;done
K=$($B $R/people/unique.py $D);echo $K|wc -w
echo $K|tr ' ' '\n'|xargs -n 25|while read -r L;do $B $R/people/arms.py $D $L </dev/null;done >$D/arms.log 2>&1
$B $D/merge.py;$B $R/people/headfix.py $D $K >$D/heads.log 2>&1;NOARMS=1 $B $D/merge.py
$B $R/people/paint.py $D $K >$D/paint.log 2>&1;$B $R/people/pack_fig.py $D >$D/pack.log 2>&1;tail -2 $D/pack.log
