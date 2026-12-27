# prep.sh : the painter's tones, with the gown's tint; before people/all.sh
R=~/.cache/robinhood-rs/remake; cd ~/.t3/worktrees/RobinHood/remake-map; JOBS=2 nice -n 19 $R/blender/bin/python $R/people/paint.py $R/marian calibrate && $R/blender/bin/python $R/marian/tint.py
