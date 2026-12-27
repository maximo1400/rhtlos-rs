# after the crossbowman: both hooded men, painted and packed
R=~/.cache/robinhood-rs/remake;B="nice -n 15 $R/blender/bin/python";export JOBS=5;cd ~/.t3/worktrees/RobinHood/remake-map
until [ -s $R/crossbowman2/again.log ];do sleep 5;done
for f in $R/merryman_bow2 $R/merryman_staff2;do
 export PYTHONPATH=$f DROP=$(cat $f/drop.txt)
 $B $R/people/paint.py $f $($B $R/people/unique.py $f) >$f/paint.log 2>&1
 $B $R/people/pack_fig.py $f >$f/pack.log 2>&1;$B $f/gaps.py >$f/gaps.log 2>&1
 echo $f;tail -2 $f/pack.log;tail -2 $f/gaps.log
done
