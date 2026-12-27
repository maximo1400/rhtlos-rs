cd ~/.t3/worktrees/RobinHood/remake-map; R=~/.cache/robinhood-rs/remake; py=$R/blender/bin/python; export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1
[ -n "$CAL" ] && nice -n 19 $py $R/people/paint.py $R/$1 calibrate
K=$(printf '%s\n' ${@:3} | cut -d: -f1 | sort -u)
nice -n 19 $py $R/people/paint.py $R/$1 $K && $py $R/people/side.py $R/$1 $2 ${@:3}
