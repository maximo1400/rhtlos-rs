# all.sh FOLDER: paints every distinct picture (unique.py) and packs. SKIP=1 keeps those already in out3
cd ~/.t3/worktrees/RobinHood/remake-map; R=~/.cache/robinhood-rs/remake; D=$R/$1; py=$R/blender/bin/python; export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 JOBS=${JOBS:-4}
K=$($py $R/people/unique.py $D | tail -1); [ -n "$K" ] || { echo "no list of pictures"; exit 1; }
# pictures of repeats, left by other runs, would show old poses
for f in $D/out3/*.png; do k=$(basename $f .png); case " $K " in *" $k "*) ;; *) rm -f $f;; esac; done
nice -n 19 $py $R/people/paint.py $D $K >$D/paint.log 2>&1 || { tail -3 $D/paint.log; exit 1; }
nice -n 19 $py $R/people/pack_fig.py $D
