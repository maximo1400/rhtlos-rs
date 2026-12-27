# Guisbourne, second pass

The bank contains 125 animation groups, 756 frame references and 342 distinct pictures. index.py groups references by the 16 sprite bank IDs together. poses.npz has names, cam and an ANIM_FRAME array for every reference. out2 holds matching transparent RGBA atlases. Repeated frames are hard links. No ground shadows or game pack are included.

## Review

- before_after.png and stance.png show original, first version, revision in that order. game.png and close.png show the original and the revision across 16 directions.
- walk.png, run.png, strikes.png and falls.png show original then revision in directions 8, 4, 0 and 12. check0.png through check8.png cover all distinct pictures. A long weapon may leave the crop on the small sheets.
- audit.txt records the loop joins, atlas edge checks and silhouette intersection over union, weakest first. The last column is the weakest direction. v1 holds the original standing and walking pass.

## Continue

Run from the remake-map worktree. The two Python environments live alongside this directory. The render scripts use at most two threads and put temporary files under tmp here.

    cd /home/max/.t3/worktrees/RobinHood/remake-map
    D=/home/max/.cache/robinhood-rs/remake/guisbourne
    export TMPDIR=$D/tmp PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=2
    py=$D/../fit/bin/python
    nice -n 19 g++ -O3 -shared -fPIC "$D/scan.cpp" -o "$D/scan.so"
    bash "$D/finalize.sh" 3_0 52_7
    # After an edit affecting all poses
    bash "$D/all.sh"

Recompile only after changing scan.cpp or moving machines. finalize.sh rebuilds poses.npz from base.npz and raw, validates lengths, renders the named unique pictures and anything missing a done marker, updates aliases, then regenerates the sheets and audit. Supply the first key for each shared picture from index.py. To render one pose without rebuilding the archive, use bash "$D/batch.sh" 52_7. Avoid editing hard-linked PNGs in place.

## Geometry and rendering

model.py builds the mesh in anatomical right, forward, up coordinates. The chest joint is the shoulder centre. Each unit is one game pixel. mesh.py and lion.py adapt the soldier mesh helpers and shield contours. The revised head has parted locks and a tapered back. Shoulder, leg and torso widths are adjusted from the joint fit. swF selects a drawn sword, haR is the grip and swT is its point. scA and scB mark the scabbard.

fast.py uses Blender bpy to build and triangulate the mesh and calculate face normals. scan.cpp rasterizes them with four subpixel samples per output pixel, a depth outline and deterministic lighting. This replaces the noisy Cycles pass. bake.py and render.sh remain for lighting experiments only. The 4 × 4 grid uses four output pixels per native pixel, elevation 35 degrees, direction 0 away, 4 right and 8 toward camera. Native cell width U = PNG width / 16. PAD = (U - 110) / 2. Origin is (55 + PAD, 85 + PAD) before camera offset. PAD is 30 for drawn swords and groups 118 and 120, otherwise zero. Read the actual width for aliases.

## Fitting

fit.py and finish.py are the initial Robin-based calibration and standing/walk solve. The revised result was saved as base.npz. finish.py alone writes a partial poses.npz. Use assemble.py to restore the full archive. shape.npz holds the fixed lengths and radii. blades.py estimates blade lines from thin steel pixels across the views. more.py fits silhouettes and colour regions using Robin, Soldier A and Guisbourne seeds. It cycles through subsets of the 16 views and finishes with all views together. raw stores each extra pose. retry.py tried alternate starting poses. correct.py supplies further hand-set seeds for the ladder, recoveries and blade positions. These fitting scripts are historical steps and need not be rerun to render. Keep a copy of raw before trying new fits.

assemble.py applies contact and scabbard adjustments, face turns, aliases and length checks. contact.py locks support phases in the run and alert walk. The source repeats each running picture twice and holds two pictures in the walk. These holds are preserved, including their timing limitations. Feet outside the locked phases are estimated, especially on stairs and during fast changes of stance. No in-engine playback test was performed.
