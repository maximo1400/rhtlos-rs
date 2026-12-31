#!/usr/bin/env bash
# Run from the repository root. Use a separate output directory for this costume.
set -euo pipefail
D=${1:?provide a build directory}
shift
if [[ $# -gt 0 && -d "$D/out3" ]]; then
    echo "Use a fresh directory for a partial bake to avoid including stale poses." >&2
    exit 1
fi
P=${PYTHON:-python3}
export FIG_SCALE=${FIG_SCALE:-4}
export JOBS=${JOBS:-6} OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1
A=tools/art
copy_fit() {
    local file="$1" root="${RH_FIT_DIR:-$HOME/.cache/robinhood-rs/remake}"
    local source="$root/$file"
    if [[ -z ${RH_FIT_DIR:-} && -f "$A/$file" ]]; then source="$A/$file"; fi
    if [[ ! -f "$source" ]]; then
        echo "Missing local character fit $source. Set RH_FIT_DIR to your fitting cache." >&2
        exit 1
    fi
    cp "$source" "$D/"
}
mkdir -p "$D"
if [[ -d "$D/out3" && -f "$D/look.py" ]]; then
    case ${HERO:-robin} in
        robin) source_rig=robin2 ;;
        will) source_rig=willscarlet ;;
        staff) source_rig=merryman_staff ;;
        bowman) source_rig=merryman_bow ;;
        soldier) source_rig=soldier_a ;;
        archer) source_rig=archer ;;
        spearman) source_rig=guard_a ;;
        knight) source_rig=soldier_b ;;
        crossbowman) source_rig=crossbowman ;;
        stuteley) source_rig=stuteley ;;
        tuck) source_rig=tuck ;;
        john) source_rig=littlejohn ;;
        marian) source_rig=marian ;;
        *) echo "Unknown hero" >&2; exit 1 ;;
    esac
    if ! cmp -s "$D/look.py" "$A/$source_rig/look.py"; then
        echo "Use a separate build directory for each hero." >&2
        exit 1
    fi
fi
cp "$A"/{paint.py,pack_fig.py,white_hart/{model,colors}.py,robin2/{look.py,poses.npz},robin/add_bow.py} "$D/"
cp "$A/robin2/model.py" "$D/base_robin.py"
cp "$A/robin2/colors.py" "$D/base_colors.py"
cp "$A/robin/sword.py" "$D/model_sword.py"
case ${HERO:-robin} in
    robin) echo '1.031 0' > "$D/stretch.txt" ;;
    knight)
        cp "$A/white_hart/north_star.py" "$D/"
        cp "$A"/soldier_b/look.py "$D/"
        copy_fit soldier_b/poses.npz
        cp "$A/soldier_b/model.py" "$D/base_knight.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/knight.py" "$D/model.py"
        cp "$A/white_hart/knight_colors.py" "$D/colors.py"
        export CHARACTER="Soldier B00.rhs"
        DROP=$(cat "$A/soldier_b/drop.txt")
        export DROP
        echo "1 0" > "$D/stretch.txt" ;;
    spearman)
        cp "$A/white_hart/north_star.py" "$D/"
        cp "$A"/guard_a/look.py "$D/"
        copy_fit guard_a/poses.npz
        cp "$A/guard_a/model.py" "$D/base_guard.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/spearman.py" "$D/model.py"
        cp "$A/white_hart/spearman_colors.py" "$D/colors.py"
        export CHARACTER="Guard A00.rhs"
        DROP=$(cat "$A/guard_a/drop.txt")
        export DROP
        echo "1 0" > "$D/stretch.txt" ;;
    archer|crossbowman)
        cp "$A/white_hart/north_star.py" "$D/"
        cp "$A"/"$HERO"/{look.py,poses.npz} "$D/"
        cp "$A/$HERO/model.py" "$D/base_$HERO.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/$HERO.py" "$D/model.py"
        cp "$A/white_hart/${HERO}_colors.py" "$D/colors.py"
        if [[ $HERO == crossbowman ]]; then
            cp "$A/crossbowman/placement.py" "$D/"
            cp "$A/crossbowman/aliases.json" "$A/white_hart/crossbow_motion.py" "$D/"
            "$P" "$D/crossbow_motion.py" "$D"
        fi
        export CHARACTER=${HERO^}00.rhs
        DROP=$(cat "$A/$HERO/drop.txt")
        export DROP
        echo "1 0" > "$D/stretch.txt" ;;
    soldier)
        cp "$A/white_hart/north_star.py" "$D/"
        cp "$A"/soldier_a/{look.py,sl.py,poses.npz,pads.json} "$D/"
        cp "$A/soldier_a/model.py" "$D/base_soldier.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/soldier.py" "$D/model.py"
        cp "$A/white_hart/soldier_colors.py" "$D/colors.py"
        export DROP=118,119,120,121,127,178,179
        echo "1 0" > "$D/stretch.txt" ;;
    bowman|staff)
        rig=merryman_bow
        if [[ $HERO == staff ]]; then rig=merryman_staff; fi
        cp "$A"/"$rig"/{look.py,poses.npz} "$D/"
        cp "$A/merryman_bow/model.py" "$D/base_bowman.py"
        cp "$A/merryman_bow/colors.py" "$D/bowman_palette.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/bowman.py" "$D/model.py"
        cp "$A/white_hart/bowman_colors.py" "$D/colors.py"
        if [[ $HERO == staff ]]; then
            mv "$D/model.py" "$D/hart_bowman.py"
            mv "$D/colors.py" "$D/bowman_colors.py"
            cp "$A/white_hart/staff.py" "$D/model.py"
            cp "$A/white_hart/staff_colors.py" "$D/colors.py"
        fi
        echo '1 0' > "$D/stretch.txt" ;;
    stuteley)
        cp "$A"/stuteley/{look.py,poses.npz} "$D/"
        cp "$A/stuteley/model.py" "$D/base_stuteley.py"
        cp "$A/stuteley/colors.py" "$D/stuteley_palette.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/stuteley.py" "$D/model.py"
        cp "$A/white_hart/stuteley_colors.py" "$D/colors.py"
        echo '1 0' > "$D/stretch.txt" ;;
    tuck)
        cp "$A"/tuck/{look.py,poses.npz} "$D/"
        copy_fit tuck/robe.npz
        cp "$A/tuck/model.py" "$D/base_tuck.py"
        cp "$A/tuck/colors.py" "$D/tuck_palette.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/tuck.py" "$D/model.py"
        cp "$A/white_hart/tuck_colors.py" "$D/colors.py"
        echo '0.965 0' > "$D/stretch.txt" ;;
    john)
        cp "$A"/littlejohn/{look.py,poses.npz} "$D/"
        cp "$A/littlejohn/model.py" "$D/base_john.py"
        cp "$A/littlejohn/colors.py" "$D/john_palette.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/john.py" "$D/model.py"
        cp "$A/white_hart/john_colors.py" "$D/colors.py"
        echo '0.98 0' > "$D/stretch.txt" ;;
    marian)
        cp "$A"/marian/{look.py,poses.npz} "$D/"
        copy_fit marian/shape.npz
        cp "$A/marian/model.py" "$D/base_marian.py"
        cp "$A/marian/colors.py" "$D/marian_palette.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/marian.py" "$D/model.py"
        cp "$A/white_hart/marian_colors.py" "$D/colors.py"
        echo '1.022 0.1' > "$D/stretch.txt" ;;
    will)
        cp "$A"/willscarlet/{look.py,poses.npz} "$D/"
        cp "$A/willscarlet/model.py" "$D/base_will.py"
        mv "$D/model.py" "$D/hart_robin.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/will.py" "$D/model.py"
        cp "$A/white_hart/will_colors.py" "$D/colors.py"
        echo '0.96 1.6' > "$D/stretch.txt" ;;
    *) echo "Unknown hero" >&2; exit 1 ;;
esac
echo '.24' > "$D/rim.txt"
g++ -O3 -fPIC -shared "$A/gbuf.cpp" -o "$D/gbuf.so"
"$P" - "$D" "$@" > "$D/keys" <<'PY'
import sys, contextlib, io
import numpy as np
sys.path.insert(0,sys.argv[1])
with contextlib.redirect_stdout(io.StringIO()):
    from look import byid
z = set(np.load(sys.argv[1]+'/poses.npz').files)
seen = set()
for a, groups in byid.items():
    if a == 136:  # Keep the existing leaf pile.
        continue
    if sys.argv[2:] and str(a) not in sys.argv[2:]:
        continue
    for k in range(len(groups[0]['frames'])):
        key = f'{a}_{k}'
        ids = {g['frames'][k][0] for g in groups[:16]}
        if key in z and ids-seen:
            print(key)
            seen.update(ids)
PY
mapfile -t poses < "$D/keys"
echo "Rendering ${#poses[@]} poses"
test "${#poses[@]}" -gt 0
"$P" "$D/paint.py" "$D" "${poses[@]}" > "$D/bake.log"
"$P" "$D/pack_fig.py" "$D"
