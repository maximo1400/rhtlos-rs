#!/bin/sh
# run.sh SCRIPT ARGS : torch python, niced, from the worktree
O=~/.cache/robinhood-rs/remake/marian; cd ~/.t3/worktrees/RobinHood/remake-map; export TMPDIR=$O/tmp PYTHONDONTWRITEBYTECODE=1 OMP_NUM_THREADS=2; s=$1; shift; exec nice -n 19 ~/.cache/robinhood-rs/remake/fit/bin/python $O/$s "$@"
