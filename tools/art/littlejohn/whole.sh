#!/bin/sh
# whole.sh : calibrate, own hair tones, paint everything, pack, judge
R=~/.cache/robinhood-rs/remake; export JOBS=2 OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1; cd ~/.t3/worktrees/RobinHood/remake-map; L=$R/littlejohn
nice -n 19 $R/blender/bin/python $R/people/paint.py $L calibrate >/dev/null; $R/venv/bin/python $L/hairtones.py
export DROP=120,121,179; bash $R/people/all.sh littlejohn > $L/pack.log 2>&1; nice -n 19 $R/blender/bin/python $R/people/judge.py $L
