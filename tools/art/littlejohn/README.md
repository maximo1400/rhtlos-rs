# Little John as a figure

A 3D figure of Little John, posed on the original's pictures and painted in its sixteen directions, with all 111 of his animations (735 of 736 frames, 357 distinct pictures).
Not made: 136 (the leaf heap he hides under, one direction). Left to the original in the pack: 120, 121, 179 (lying over a carrier's shoulder, cut out by the carrier).

## Results
- `pack/Characters`: the pack for the game (RH_PEOPLE_DIR=.../littlejohn/pack to try it)
- `poses.npz`: joints of every frame (`ANIM_FRAME`, `names`, `cam`); `clk` = under the leaf cloak, `clo` = throwing it off (z: stage 1-3)
- `out3/`: the painted pictures (people/paint.py); `judge.txt`: how far each is from the original in colour, worst first
- `sheet_idle.png`, `sheet_judge.png`: original beside ours; `sheet_game_walk.png`, `sheet_game_fight.png`: in the game, original above

## Again
    ./run.sh finish.py          # res_*.pt and rf/refit -> poses.npz
    sh whole.sh                 # calibrate, paint, pack, judge (two processes, about 15 minutes on a quiet machine)
    sh pp.sh sheet.png 3_0:8 6_4:4   # a few pictures beside the original
    sh shots.sh                 # in the game
    sh ar.sh ; diffmap.py d.png 3_0:8  # outline against the original's

## How it was made
1. `calib.py`: bone lengths, thicknesses and colours over ten poses together (`shape.pt`).
2. `fk.py`, `run.py`: each picture's pose from all sixteen views at once. `near.py`, `both.py`, `roll.py`, `bend.py`, `headfix.py` for stubborn ones; all write `res_*.pt`, the lowest loss wins; `drop.py`, `pick.py` choose by hand; `show.py` draws the bones over the original. Environment: HEAD=1 looks ahead, NOFLOOR=1 on ladders, CROSS=1 crossed feet.
3. `finish.py`: smooths the loops, plants standing feet, puts hands on the staff; arms by hand for 135:1-3; takes the better ones of `rf/refit`.
4. `model.py` (body; `PLUMP` is the width of the original's dark edge), `colors.py`, `hairtones.py` (hair colours after calibration).
`rf/` is the figure without his staff, for people/refit.py: `rfprep.py`, then `refit.py .../littlejohn/rf KEY..`, then look at the results before `finish.py` takes them (SKIP).
`bake.py`, `fast.py`, `tune.py`, `scan.cpp`: the earlier renderers, no longer used.
