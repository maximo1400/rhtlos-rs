#!/bin/bash
# six.sh calibrate|KEY... : from the worktree (env JOBS SKIP)
cd ~/.t3/worktrees/RobinHood/remake-map; R=~/.cache/robinhood-rs/remake; py=$R/blender/bin/python; export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 JOBS=${JOBS:-2}
if [ "$1" = calibrate ]; then for v in 0 1 2 3 4 5; do nice -n 19 $py $R/people/paint.py $R/soldier_a/c$v calibrate; done; else exec nice -n 19 $py $R/soldier_a/six.py "$@"; fi
