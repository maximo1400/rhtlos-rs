# Friar Tuck: how to go on
- Poses: `run.sh run.py PART A:F,..` (fk.py) -> res_PART.pt; `pts.json` = places read off the original with ruler.py. res_turned/kneel/club/zfix win over a lower loss.
- `run.sh finish.py; run.sh clubdir.py; run.sh finish.py; run.sh things.py` -> poses.npz (loops, standing feet, club at the belt, arrow, bone, cord, cloak).
- Look: model.py, colors.py. `CAL=1 people/go.sh tuck ..` rewrites tones.npz: ALWAYS run tonefix.py after it. Then `JOBS=2 people/all.sh tuck` -> out3, pack/Characters. people/refit.py does not fit him (it leaves peu, chu, hdf, hdu, club as they were).
- Views: side.sh OUT A_K:D .. ; shots.sh (in the game); meancol.py (cloth colour against the original).
- Not made: 136 (leaf heap without him). Old Blender path: bake.py, render.sh; fast.py/scan.cpp a quick substitute, both unused now.
