# Lady Marian as a figure

A 3D figure of Lady Marian, posed on the original's pictures and rendered in its sixteen directions.
Done: animations 0-12 and 134 (standing, turns, walk, run, cloak drawn shut): 95 frames, 57 distinct pictures. The rest has no poses yet.

- `standing.png`, `detail.png`, `painted.png`, `measurements.txt`: the first study
- `fk.py`: the jointed figure for fitting: bones of fixed length, the gown as rings round both legs, the cloak as a free sheet of 8 x 9 points with its own edge lengths
- `calib.py`, `calib_frames.py`: lengths and widths from nine poses together -> `shape.pt`
- `run.py ANIM,..`: each distinct picture -> `res.pt`; `arms.py ANIM,..` (`BENT=2` when she runs): other ways of holding the arms
- `finish.py`: `res.pt` -> `poses.npz` (loops smoothed, standing feet pinned, 134 closed by hand) and `shape.npz`
- `model.py`: the mesh. `fast.py` + `scan.cpp`: the renderer in use, under a second a picture (`f.sh`, all of `poses.npz` into `out2/`, PAD 40). `bake.py`, `bl.sh`, `all.sh`: the slow Blender one, same look
- `check.py`: overlap and colours by region; `cmp.py`, `sheets.sh`: comparison sheets; `../people/pack_fig.py`: `pack/Characters`, `overlap.txt`

    g++ -O3 -march=native -shared -fPIC -o scan.so scan.cpp
    ./run.sh run.py 13,14,15     # then add the ids to ANIMS in finish.py
    ./run.sh finish.py && ./f.sh && ./sheets.sh

## All movements (27 Dec)
Order: fitall.sh (more.py: poses to res/), arms3.py (weapon poses), again.py KEYS (many starts), steady.py fit / choose (arms that jump; res/ and res2.pt), run.sh finish.py (poses.npz), final.sh (tones, paint, pack, judge).
Shape after the game's manual, colours in colors.py, outline strength rim.txt. Movements 120, 121, 127, 179 stay original (DROP in final.sh); 136 is the leaf pile without her.
