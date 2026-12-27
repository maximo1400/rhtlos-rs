#!/bin/sh
# bl.sh OUT ANIM:FRAME.. : renders poses.npz (or POSES=file), niced
O=~/.cache/robinhood-rs/remake/marian; cd ~/.t3/worktrees/RobinHood/remake-map; export TMPDIR=$O/tmp PYTHONDONTWRITEBYTECODE=1 OMP_NUM_THREADS=2 OPENBLAS_NUM_THREADS=1 THREADS=2; o=$1; shift
exec nice -n 19 ~/.cache/robinhood-rs/remake/blender/bin/python $O/bake.py $O/${POSES:-poses.npz} $O/$o "$@"
