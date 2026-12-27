D=$(dirname $(realpath $0));cd ~/.t3/worktrees/RobinHood/remake-map;Y="nice -n 15 $D/../blender/bin/python"
export JOBS=5
if [ ! -e $D/heads.done ];then (cd $D;$Y -c "from fallback import retain;print(*[k for k in sorted(retain) if k[:2] not in ('0_','6_')])")|tr ' ' '\n'|xargs -n 20 >$D/heads.lst
while read -r L;do k=${L%% *};grep -q "^$k$" $D/heads.did 2>/dev/null&&continue;$Y $D/../people/headfix.py $D $L </dev/null&&echo $k>>$D/heads.did;done<$D/heads.lst;touch $D/heads.done;fi
echo heads done
$Y $D/repaint.py >/dev/null
echo painted $(ls $D/results|wc -l)
