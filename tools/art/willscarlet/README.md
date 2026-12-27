# Will Scarlet

Standing (3, twelve entries, four distinct) and walk (6, twenty-two entries). The standing comparisons put each original on the left and the model on the right. game.png is at native size, close.png at four times that. walk.png reads left to right with each original above its render in directions 8, 4, 0 and 12. The first block is frames 0–10 and the second is 11–21. bones3.png and bones6.png show the joints over the original.

The out2 PNGs are transparent, shadowless 4 × 4 banks in direction order, 440 pixels per cell, four samples per native pixel on each axis, PAD=0. Ground shadows are added for comparison only. poses.npz holds ANIM_FRAME arrays, names and cam. Coordinates are right, forward, up. The first twenty joints match Robin's order. end is the chain attachment and ball is the flail head. The shield stays on the back. I did not see a separate sword in the standing or walking frames. The small marks inside some red checks were too faint to identify.

## Rebuild

Run in Bash from the remake-map worktree. These commands overwrite this folder's generated poses and images.

    cd /home/max/.t3/worktrees/RobinHood/remake-map
    D=$HOME/.cache/robinhood-rs/remake/willscarlet
    export TMPDIR="$D/tmp" PYTHONDONTWRITEBYTECODE=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=2
    P=$D/../venv/bin/python
    nice -n 19 "$P" "$D/source.py"
    nice -n 19 "$P" "$D/land.py" > "$D/points.txt"
    nice -n 19 "$D/../fit/bin/python" "$D/fit.py"
    nice -n 19 "$P" "$D/finish.py"
    bash "$D/all.sh"

For one pose use bash "$D/render.sh" 3:0 and then nice -n 19 "$P" "$D/compare.py". For changes to the mesh or palette run all.sh. check.py populates the repeated standing PNGs, checks lengths, contact and image bounds, and draws the walk comparison. Use render.log for progress.

## Continuing

source.py decodes the original banks. land.py estimates the head and flail centers by least squares from color masks over sixteen directions. fit.py starts from Robin's corresponding limb directions with Will's stance and grip priors. It optimizes projected silhouettes over all directions with shared lengths and widths, freezes dimensions for the last iterations and saves calib.npz. The lengths vector stores hip and shoulder spans, thigh, shin, foot, upper arm, forearm, hand, torso, lower tunic half-width and depth, chest half-width and depth and sleeve radius. The mesh rounds and tapers these measurements by eye.

finish.py applies cyclic smoothing and two-link IK. The flat planted ankle and toe move back 2.1 units per frame from local phase 6 through 14, with the opposite leg offset by eleven frames. The original repeats pictures at 6–7 and 18–19. Those entries have individual foot positions here to maintain contact. The travel rate is estimated from the sprite, and the loop has not been tested against engine displacement. The chain hangs vertically. The hands, face and collar are interpretations of very few pixels.

For more actions load the lengths from calib.npz into L without gradients, change the frame list, priors and landmark masks, and replace the standing and walk-specific constraints in finish.py. Save new keys separately before merging. model.py builds a mesh directly from a pose dictionary. The shield follows the chest, the helmet-free head looks forward, and the grip and hanging chain assume the current carry pose. Combat will need separate weapon orientations and shield placement.

## Verification

The 34 banks contain 544 views. Mean silhouette intersection over union is 0.800 for both animations at native resolution. The lowest individual walking view scores 0.693. The shield profile and arm positions still differ from the original. The neck joint is solved between chest and head with lengths 5 and 3.5. Run loop.py with the venv Python to compare seam displacement and acceleration against the other steps. Across frame 21 to 0 the planted left ankle and toe each move exactly 2.1 units backward. The largest joint displacement at the seam is 3.60 units, compared with 4.54 elsewhere.
