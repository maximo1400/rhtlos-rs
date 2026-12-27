#!/bin/bash
set -eu
D=$(dirname "$(realpath "$0")")
cd /home/max/.t3/worktrees/RobinHood/remake-map
export TMPDIR=$D/tmp PYTHONDONTWRITEBYTECODE=1 OMP_NUM_THREADS=2 OPENBLAS_NUM_THREADS=1 THREADS=2 XDG_CACHE_HOME=$D/tmp BLENDER_USER_CONFIG=$D/tmp
exec nice -n 19 "$D/../blender/bin/python" "$D/batch.py" "$@"
