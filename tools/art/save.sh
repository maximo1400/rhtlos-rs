# save.sh FOLDER NAME: copies a finished figure's sources into the repo's tools/art/NAME
D=$1;T=~/.t3/worktrees/RobinHood/remake-map/tools/art/$2;mkdir -p $T
for f in model.py colors.py look.py merge.py tint2.py drop.txt differ.txt rim.txt stretch.txt poses.npz seq.json tones.npz tones_cal.npz;do [ -e $D/$f ] && cp $D/$f $T/;done;ls $T | wc -l
