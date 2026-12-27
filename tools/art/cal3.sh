cd ~/.t3/worktrees/RobinHood/remake-map; D=$1; JOBS=2 nice $D/../blender/bin/python $D/../people/paint.py $D calibrate >$D/cal.log && cp $D/tones.npz $D/tones_cal.npz
