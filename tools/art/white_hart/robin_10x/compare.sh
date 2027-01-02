#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
art=$(dirname "$(dirname "$here")")
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
cp "$art"/{paint.py,white_hart/{model,colors}.py,robin2/poses.npz,robin/add_bow.py} "$stage/"
cp "$art/robin2/model.py" "$stage/base_robin.py"
cp "$art/robin2/colors.py" "$stage/base_colors.py"
cp "$art/robin/sword.py" "$stage/model_sword.py"
echo '1.031 0' > "$stage/stretch.txt"
echo '.24' > "$stage/rim.txt"
g++ -O3 -shared -fPIC "$art/gbuf.cpp" -o "$stage/gbuf.so"
OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 PYTHONPATH="$stage" "${PYTHON:-$HOME/.cache/robinhood-rs/remake/blender/bin/python}" "$here/compare.py" "$stage" "$@"
