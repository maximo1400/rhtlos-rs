#!/bin/sh
# f.sh [ANIM:FRAME..] : fast.py, niced
O=~/.cache/robinhood-rs/remake/marian; cd ~/.t3/worktrees/RobinHood/remake-map; export TMPDIR=~/.cache/robinhood-rs/remake/tmp PYTHONDONTWRITEBYTECODE=1 OMP_NUM_THREADS=2 OPENBLAS_NUM_THREADS=1; mkdir -p $TMPDIR
exec nice -n 19 ~/.cache/robinhood-rs/remake/blender/bin/python $O/fast.py "$@"
