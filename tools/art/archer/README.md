# Archer 00–05

## Current pack

Use pack/ as RH_PEOPLE_DIR. The game loads the files in pack/Characters/. Nothing here needs to be copied into the original game to review it.

- idle.png compares the nine distinct idle pictures in directions 6–10. painted_game.png and painted_close.png show standing in 16 directions. painted_variants.png shows all six colours. painted_walk.png covers the walk.
- worst24.png and next36.png show the original, previous version and new fit at two angles per pose. These include the rejected fits for inspection. painted40.png compares the lowest silhouette overlaps among the actual replacements.
- shots2/day.png and shots2/night.png show zoom 2. Columns show the original, the original with lighting and outlines, and the remake. Remade scenery and occlusion can change too. The earlier shots/ and out2/ folders are historical.
- gaps.log records coverage, parity.txt checks against independent renders, and rims.log compares the idle outline to the original.

The six banks contain 35,904 distinct frame IDs. The replacement has 32,736 frames in 282 files. The other 3,168 IDs deliberately fall back to original art. drop.txt lists movements 118–121, 127, 178 and 179 for carried or curled figures, 36, 37, 49, 158–160, 229 and 230 for low transitions and related holds and reversals, and 75 for an inaccurate bow swing. As in the shared packer, IDs also used by retained movements still receive replacements.

## Rebuild

Run from the map worktree with the existing model, poses and calibrated colour tables. The shared painter supplies tones and materials at four samples per axis. direct.py reuses that field for six palettes before packing at twice the original resolution. The cache keys include each pose, the model, renderer, rim strength and tables. Use a fresh finalcache directory if the original game data changes.

```bash
cd /home/max/.t3/worktrees/RobinHood/remake-map
export W="$PWD" A=/home/max/.cache/robinhood-rs/remake/archer
export TMPDIR="$A/tmp" P="$A/../venv/bin/python" B="$A/../blender/bin/python"
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 RAYON_NUM_THREADS=2 JOBS=2 PYTHONDONTWRITEBYTECODE=1
unset CHARACTER RIM DROP PREVIEW
nice -n 19 "$B" "$A/direct.py" "$A"
nice -n 19 "$P" "$A/gaps.py"
nice -n 19 "$P" "$A/idle.py"
nice -n 19 bash "$A/check_last.sh"
nice -n 19 "$P" "$A/refit_review.py" review
nice -n 19 "$P" "$A/../people/rims.py" "$A" 0_0
```

aliases.json maps 876 animation entries to 374 distinct pose grids. Each grid in out3/ is four columns by four rows in direction order. Keep poses.npz, model.py, palette.py, colors.py, rim.txt and tones.npz alongside paint1/tones.npz through paint5/tones.npz. The additional colour folders contain independent render samples. The saved poses include 60 bow-aware fits, selected from Archer and Guisbourne starts, followed by arm and head corrections on nine idle pictures. update_idle.py normalizes the head distance and propagates aliases. The last/ directory stores intermediate poses, reference sheets and scores. Replaying an intermediate merge can overwrite later work.

The manual determined the silhouette. The sleeves are fuller above the elbow, the tunic ends at the hip and the hood tapers into the mantle. The colour curves keep blue-black boots on 00, lighter orange-brown leather and brighter legs on 01–03, and separate boot tones on 04 and 05. rim.txt sets extra outline darkening to zero. Surface shading still draws the edge.

## Limits

Check hand contact in fast bow strikes, especially 169 and 70. The sprite boxes can clip the bow in 122 and 206. Night shots largely show silhouettes. Still images do not establish world-space foot sliding. Earlier experimental scripts and flat rendering notes are in flat_readme.md.

## Afterwards
Hood and helmet tones were set by hand in tones.npz and paint1..5/tones.npz (saved here as tones1..5.npz), so do not calibrate again.
69 heads were found again with people/headfix.py. 270 (juggling) stays original, the balls are not made.
