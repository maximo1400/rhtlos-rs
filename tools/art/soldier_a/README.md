# The shield soldier (Soldier A00 to A05)

366 distinct pictures (812 movement entries), 16 directions, six colourings from one figure and one set of poses.

## What lies where
- model.py: the figure (mesh from joints); c0..c5/model.py wraps it (shield front in small faces so the lion is a material, parts as thick as with their outline, the free right hand on the coat, not in it).
- poses.npz: joints of every entry; made by merge.py (fits_*.pt -> fits_all.pt) and finish.py (one skeleton, still feet, smooth loops, scabbards from scabs_0.npy). Both with PY=fit ./go.sh.
- c0..c5: one folder a colouring, as people/paint.py wants it: colors.py, tones.npz (from its own original pixels), rim.txt, out3 (pictures), pack/Characters.
- pack/Characters: all six together, for the game (RH_PEOPLE_DIR=.../soldier_a/pack). Movements 118-121, 127, 178, 179 are left to the original.
- palette.py, colours.json, measures.json: tones; emblem.png (emblem.py): the lion.

## Do it again
    JOBS=3 ./six.sh calibrate      # tones of all six
    JOBS=3 ./six.sh                # paint everything (tones once, six colourings), or name keys: 3_0 54_1; SKIP=1 leaves finished ones
    JOBS=3 ./packall.sh            # pack six and join them
    PY=fit ./go.sh improve.py ID.. / lib.py ID.. / scabs.py ID..   # find a pose / the scabbard again (bank ids; then merge.py, finish.py)
    ./p.sh OUT.png 0,3 3_0:8 ...   # paint and compare enlarged
Checks: sheet.py, stick.py, contrast.py, people/judge.py, people/rims.py, gamesheet.py.

## Older
bake.py, bk.sh, pack.py, gaps.py, shadow.py (Cycles) and fast.py, scan.cpp (the same look without rays) are not used any more.

In the repository the folders c0..c5 are flattened: tonesN.npz is cN/tones.npz, look.py, colors.py, rim.txt, index.py and sl.py are the same in each.
