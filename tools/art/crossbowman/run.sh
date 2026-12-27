D=$PWD
cd /home/max/.t3/worktrees/RobinHood/remake-map
"$D/../blender/bin/python" "$D/$1.py" "${@:2}"
