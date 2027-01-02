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
case ${HERO:-robin} in
    cloaked) CHARACTER=Officer02.rhs ;;
    cloaked_red) CHARACTER=Officer03.rhs ;;
    cloaked_black) CHARACTER=Officer04.rhs ;;
    cloaked_green) CHARACTER=Officer05.rhs ;;
    cloaked*) echo "Unknown officer uniform" >&2; exit 1 ;;
esac
if [[ ${HERO:-robin} == cloaked* ]]; then
    # Older amber bakes predate character.txt.
    previous=$CHARACTER
    if [[ -e "$D/character.txt" ]]; then
        previous=$(<"$D/character.txt")
    elif [[ -d "$D/out3" ]]; then
        previous=Officer02.rhs
    fi
    if [[ $previous != "$CHARACTER" ]]; then
        echo "Use a separate directory for each officer uniform." >&2
        exit 1
    fi
fi
mkdir -p "$D"
if [[ -d "$D/out3" && -f "$D/look.py" ]]; then
    case ${HERO:-robin} in
        robin|robin_mh) source_rig=robin2 ;;
        will|will_mh) source_rig=willscarlet ;;
        staff|staff_mh) source_rig=merryman_staff ;;
        bowman|bowman_mh) source_rig=merryman_bow ;;
        soldier|soldier_mh) source_rig=soldier_a ;;
        archer|archer_mh) source_rig=archer ;;
        spearman|spearman_mh) source_rig=guard_a ;;
        cloaked|cloaked_red|cloaked_black|cloaked_green) source_rig=officer ;;
        officer|officer_mh) source_rig=officer_b ;;
        lancer|lancer_mh) source_rig=guard_b ;;
        sheriff_mh) source_rig=soldier_b ;;
        knight|knight_mh) source_rig=soldier_b ;;
        crossbowman|crossbowman_mh) source_rig=crossbowman ;;
        stuteley|stuteley_mh) source_rig=stuteley ;;
        tuck|tuck_mh) source_rig=tuck ;;
        john|john_mh) source_rig=littlejohn ;;
        marian|marian_mh) source_rig=marian ;;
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
    robin_mh)
        mv "$D/model.py" "$D/hart_robin.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A"/white_hart/{robin_10x/sculpt.py,robin_head.npz} "$D/"
        cp "$A/white_hart/robin_mh.py" "$D/model.py"
        cp "$A/white_hart/robin_mh_colors.py" "$D/colors.py"
        echo '1.031 0' > "$D/stretch.txt" ;;
    robin) echo '1.031 0' > "$D/stretch.txt" ;;
    cloaked|cloaked_red|cloaked_black|cloaked_green)
        cp "$A/white_hart/north_star.py" "$D/"
        cp "$A"/officer/look.py "$D/"
        cp "$A/officer_b/model.py" "$D/base_officer.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A"/white_hart/{officer.py,officer_colors.py,officer_mh.py,human_head.py,officer_head.npz} "$D/"
        cp "$A/white_hart/cloaked.py" "$D/model.py"
        cp "$A/white_hart/cloaked_colors.py" "$D/colors.py"
        copy_fit officer/poses.npz
        echo "$CHARACTER" > "$D/character.txt"
        export CHARACTER
        DROP=$(cat "$A/officer/drop.txt")
        export DROP
        echo "1 0" > "$D/stretch.txt" ;;
    officer|officer_mh)
        cp "$A/white_hart/north_star.py" "$D/"
        cp "$A"/officer_b/look.py "$D/"
        copy_fit officer_b/poses.npz
        cp "$A/officer_b/model.py" "$D/base_officer.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/officer.py" "$D/model.py"
        cp "$A/white_hart/officer_colors.py" "$D/colors.py"
        if [[ $HERO == officer_mh ]]; then
            mv "$D/model.py" "$D/officer.py"
            cp "$A"/white_hart/{human_head.py,officer_head.npz} "$D/"
            cp "$A/white_hart/officer_mh.py" "$D/model.py"
        fi
        export CHARACTER="Officier B00.rhs"
        DROP=$(cat "$A/officer_b/drop.txt")
        export DROP
        echo "1 0" > "$D/stretch.txt" ;;
    lancer|lancer_mh)
        cp "$A/white_hart/north_star.py" "$D/"
        cp "$A"/guard_b/look.py "$D/"
        copy_fit guard_b/poses.npz
        cp "$A/guard_b/model.py" "$D/base_lancer.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/lancer.py" "$D/model.py"
        cp "$A/white_hart/lancer_colors.py" "$D/colors.py"
        if [[ $HERO == lancer_mh ]]; then
            mv "$D/model.py" "$D/lancer.py"
            cp "$A/white_hart/lancer_mh.py" "$D/model.py"
            mv "$D/colors.py" "$D/armour_colors.py"
            cp "$A"/white_hart/{guard_portrait.py,robin_head.npz} "$D/"
            cp "$A/white_hart/guard_portrait_colors.py" "$D/colors.py"
        fi
        export CHARACTER="Guard B00.rhs"
        DROP=$(cat "$A/guard_b/drop.txt")
        export DROP
        echo "1 0" > "$D/stretch.txt" ;;
    sheriff_mh)
        cp "$A/soldier_b/look.py" "$D/"
        copy_fit sheriff/poses.npz
        cp "$A/officer_b/model.py" "$D/base_officer.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A"/white_hart/{north_star.py,officer_colors.py,human_head.py,officer_head.npz} "$D/"
        cp "$A/white_hart/sheriff.py" "$D/model.py"
        cp "$A/white_hart/sheriff_colors.py" "$D/colors.py"
        export CHARACTER=Sherif.rhs
        export DROP=36,37,118,119,120,121,127,178,179,219,229,230
        echo '1 0' > "$D/stretch.txt" ;;
    knight|knight_mh)
        cp "$A/white_hart/north_star.py" "$D/"
        cp "$A"/soldier_b/look.py "$D/"
        copy_fit soldier_b/poses.npz
        cp "$A/soldier_b/model.py" "$D/base_knight.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/knight.py" "$D/model.py"
        cp "$A/white_hart/knight_colors.py" "$D/colors.py"
        if [[ $HERO == knight_mh ]]; then
            mv "$D/model.py" "$D/knight.py"
            cp "$A/white_hart/knight_mh.py" "$D/model.py"
        fi
        export CHARACTER="Soldier B00.rhs"
        DROP=$(cat "$A/soldier_b/drop.txt")
        export DROP
        echo "1 0" > "$D/stretch.txt" ;;
    spearman|spearman_mh)
        cp "$A/white_hart/north_star.py" "$D/"
        cp "$A"/guard_a/look.py "$D/"
        copy_fit guard_a/poses.npz
        cp "$A/guard_a/model.py" "$D/base_guard.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/spearman.py" "$D/model.py"
        cp "$A/white_hart/spearman_colors.py" "$D/colors.py"
        if [[ $HERO == spearman_mh ]]; then
            mv "$D/model.py" "$D/spearman.py"
            cp "$A/white_hart/spearman_mh.py" "$D/model.py"
            mv "$D/colors.py" "$D/armour_colors.py"
            cp "$A"/white_hart/{guard_portrait.py,robin_head.npz} "$D/"
            cp "$A/white_hart/guard_portrait_colors.py" "$D/colors.py"
        fi
        export CHARACTER="Guard A00.rhs"
        DROP=$(cat "$A/guard_a/drop.txt")
        export DROP
        echo "1 0" > "$D/stretch.txt" ;;
    archer|crossbowman|archer_mh|crossbowman_mh)
        rig=${HERO%_mh}
        cp "$A/white_hart/north_star.py" "$D/"
        cp "$A"/"$rig"/{look.py,poses.npz} "$D/"
        cp "$A/$rig/model.py" "$D/base_$rig.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/$rig.py" "$D/model.py"
        cp "$A/white_hart/${rig}_colors.py" "$D/colors.py"
        if [[ $HERO == *_mh ]]; then
            mv "$D/model.py" "$D/ranged.py"
            mv "$D/colors.py" "$D/ranged_colors.py"
            cp "$A"/white_hart/{archer_mh_face.py,robin_head.npz} "$D/"
            cp "$A/white_hart/$HERO.py" "$D/model.py"
            cp "$A/white_hart/archer_mh_colors.py" "$D/colors.py"
        fi
        if [[ $rig == crossbowman ]]; then
            cp "$A/crossbowman/placement.py" "$D/"
            cp "$A/crossbowman/aliases.json" "$A/white_hart/crossbow_motion.py" "$D/"
            "$P" "$D/crossbow_motion.py" "$D"
        fi
        export CHARACTER=${rig^}00.rhs
        DROP=$(cat "$A/$rig/drop.txt")
        export DROP
        echo "1 0" > "$D/stretch.txt" ;;
    soldier|soldier_mh)
        cp "$A/white_hart/north_star.py" "$D/"
        cp "$A"/soldier_a/{look.py,sl.py,poses.npz,pads.json} "$D/"
        cp "$A/soldier_a/model.py" "$D/base_soldier.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/soldier.py" "$D/model.py"
        cp "$A/white_hart/soldier_colors.py" "$D/colors.py"
        if [[ $HERO == soldier_mh ]]; then
            mv "$D/model.py" "$D/watch.py"
            mv "$D/colors.py" "$D/watch_colors.py"
            cp "$A/white_hart/robin_head.npz" "$D/"
            cp "$A/white_hart/soldier_mh.py" "$D/model.py"
            cp "$A/white_hart/soldier_mh_colors.py" "$D/colors.py"
        fi
        export DROP=118,119,120,121,127,178,179
        echo "1 0" > "$D/stretch.txt" ;;
    bowman|bowman_mh|staff|staff_mh)
        rig=merryman_bow
        if [[ $HERO == staff || $HERO == staff_mh ]]; then rig=merryman_staff; fi
        cp "$A"/"$rig"/{look.py,poses.npz} "$D/"
        cp "$A/merryman_bow/model.py" "$D/base_bowman.py"
        cp "$A/merryman_bow/colors.py" "$D/bowman_palette.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/bowman.py" "$D/model.py"
        cp "$A/white_hart/bowman_colors.py" "$D/colors.py"
        if [[ $HERO == bowman_mh ]]; then
            mv "$D/model.py" "$D/forester.py"
            mv "$D/colors.py" "$D/forester_colors.py"
            cp "$A/white_hart/robin_head.npz" "$D/"
            cp "$A/white_hart/bowman_mh.py" "$D/model.py"
            cp "$A/white_hart/bowman_mh_colors.py" "$D/colors.py"
        fi
        if [[ $HERO == staff || $HERO == staff_mh ]]; then
            mv "$D/model.py" "$D/hart_bowman.py"
            mv "$D/colors.py" "$D/bowman_colors.py"
            cp "$A/white_hart/staff.py" "$D/model.py"
            cp "$A/white_hart/staff_colors.py" "$D/colors.py"
            if [[ $HERO == staff_mh ]]; then
                mv "$D/model.py" "$D/forester_staff.py"
                mv "$D/colors.py" "$D/staff_colors.py"
                cp "$A/white_hart/stuteley_head.npz" "$D/"
                cp "$A/white_hart/staff_mh.py" "$D/model.py"
                cp "$A/white_hart/staff_mh_colors.py" "$D/colors.py"
            fi
        fi
        echo '1 0' > "$D/stretch.txt" ;;
    stuteley|stuteley_mh)
        cp "$A"/stuteley/{look.py,poses.npz} "$D/"
        cp "$A/stuteley/model.py" "$D/base_stuteley.py"
        cp "$A/stuteley/colors.py" "$D/stuteley_palette.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/stuteley.py" "$D/model.py"
        cp "$A/white_hart/stuteley_colors.py" "$D/colors.py"
        if [[ $HERO == stuteley_mh ]]; then
            mv "$D/model.py" "$D/outlaw.py"
            mv "$D/colors.py" "$D/outlaw_colors.py"
            cp "$A/white_hart/stuteley_head.npz" "$D/"
            cp "$A/white_hart/stuteley_mh.py" "$D/model.py"
            cp "$A/white_hart/stuteley_mh_colors.py" "$D/colors.py"
        fi
        echo '1 0' > "$D/stretch.txt" ;;
    tuck|tuck_mh)
        cp "$A"/tuck/{look.py,poses.npz} "$D/"
        copy_fit tuck/robe.npz
        cp "$A/tuck/model.py" "$D/base_tuck.py"
        cp "$A/tuck/colors.py" "$D/tuck_palette.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/tuck.py" "$D/model.py"
        cp "$A/white_hart/tuck_colors.py" "$D/colors.py"
        if [[ $HERO == tuck_mh ]]; then
            mv "$D/model.py" "$D/habit.py"
            mv "$D/colors.py" "$D/habit_colors.py"
            cp "$A/white_hart/tuck_head.npz" "$D/"
            cp "$A/white_hart/tuck_mh.py" "$D/model.py"
            cp "$A/white_hart/tuck_mh_colors.py" "$D/colors.py"
        fi
        echo '0.965 0' > "$D/stretch.txt" ;;
    john|john_mh)
        cp "$A"/littlejohn/{look.py,poses.npz} "$D/"
        cp "$A/littlejohn/model.py" "$D/base_john.py"
        cp "$A/littlejohn/colors.py" "$D/john_palette.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/john.py" "$D/model.py"
        cp "$A/white_hart/john_colors.py" "$D/colors.py"
        if [[ $HERO == john_mh ]]; then
            mv "$D/model.py" "$D/woodsman.py"
            mv "$D/colors.py" "$D/woodsman_colors.py"
            cp "$A/white_hart/robin_head.npz" "$D/"
            cp "$A/white_hart/john_mh.py" "$D/model.py"
            cp "$A/white_hart/john_mh_colors.py" "$D/colors.py"
        fi
        echo '0.98 0' > "$D/stretch.txt" ;;
    marian|marian_mh)
        cp "$A"/marian/{look.py,poses.npz} "$D/"
        copy_fit marian/shape.npz
        cp "$A/marian/model.py" "$D/base_marian.py"
        cp "$A/marian/colors.py" "$D/marian_palette.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/marian.py" "$D/model.py"
        cp "$A/white_hart/marian_colors.py" "$D/colors.py"
        if [[ $HERO == marian_mh ]]; then
            mv "$D/model.py" "$D/velvet.py"
            mv "$D/colors.py" "$D/velvet_colors.py"
            cp "$A/white_hart/marian_head.npz" "$D/"
            cp "$A/white_hart/marian_mh.py" "$D/model.py"
            cp "$A/white_hart/marian_mh_colors.py" "$D/colors.py"
        fi
        echo '1.022 0.1' > "$D/stretch.txt" ;;
    will|will_mh)
        cp "$A"/willscarlet/{look.py,poses.npz} "$D/"
        cp "$A/willscarlet/model.py" "$D/base_will.py"
        mv "$D/model.py" "$D/hart_robin.py"
        mv "$D/colors.py" "$D/hart_colors.py"
        cp "$A/white_hart/will.py" "$D/model.py"
        cp "$A/white_hart/will_colors.py" "$D/colors.py"
        if [[ $HERO == will_mh ]]; then
            mv "$D/model.py" "$D/scarlet.py"
            mv "$D/colors.py" "$D/scarlet_colors.py"
            cp "$A/white_hart/robin_head.npz" "$D/"
            cp "$A/white_hart/will_mh.py" "$D/model.py"
            cp "$A/white_hart/will_mh_colors.py" "$D/colors.py"
        fi
        echo '0.96 1.6' > "$D/stretch.txt" ;;
    *) echo "Unknown hero" >&2; exit 1 ;;
esac
echo '.24' > "$D/rim.txt"
g++ -O3 -fPIC -shared "$A/gbuf.cpp" -o "$D/gbuf.so"
HERO=${HERO:-robin} "$P" - "$D" "$@" > "$D/keys" <<'PY'
import sys, contextlib, io, os, shutil
from pathlib import Path
import numpy as np
sys.path.insert(0,sys.argv[1])
with contextlib.redirect_stdout(io.StringIO()):
    from look import byid
# Store the bank aliases at staging time. Rendering workers need no live bank.
hero = os.environ['HERO']
if (hero.endswith('_mh') and hero != 'staff_mh') or hero.startswith('cloaked'):
    stage = Path(sys.argv[1])
    shutil.copy('tools/art/white_hart/gait.py', stage)
    from gait import walk_indices
    with (stage/'model.py').open('a') as model:
        model.write('\nfrom gait import bind_indices\n')
        model.write(f'joints = bind_indices(joints, {walk_indices(byid)!r})\n')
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
