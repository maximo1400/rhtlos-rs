# final.sh : tones, all pictures, pack, colour judge
R=~/.cache/robinhood-rs/remake; cd ~/.t3/worktrees/RobinHood/remake-map; export JOBS=2 DROP=120,121,127,179; bash $R/marian/prep.sh >$R/marian/tmp/prep.log 2>&1; bash $R/people/all.sh marian | cut -c1-900
nice -n 19 $R/blender/bin/python $R/people/judge.py $R/marian | tail -3; head -70 $R/marian/judge.txt | awk '{printf "%s ",$0} NR%5==0{print ""}'
