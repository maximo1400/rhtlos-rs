#!/bin/sh
# v.sh SCRIPT ARGS : plain python, niced, from the worktree
O=~/.cache/robinhood-rs/remake/marian; cd ~/.t3/worktrees/RobinHood/remake-map; export TMPDIR=$O/tmp PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1; s=$1; shift; exec nice -n 19 $O/../venv/bin/python $O/$s "$@"
