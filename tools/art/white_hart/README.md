# White Hart Robin

This costume uses the Robin 2 rig and animation timings. The model adds a
folded green cap, a red feather, a pleated cloak and gold oak embroidery.
The palette supplies its own lighting curve. The engine loads the baked
4× frames through its existing character cache.

The default `build(j, density=2)` doubles the samples around each loft
after facet alignment. Standing pose `134_0` has 44,152 triangles. Use
`density=1` for a 22,172-triangle version of this sculpt. Held equipment
varies by pose. The shared rig keeps its original default density.

`neckline` lowers the mantle, tunic and strap together. The collar follows
the shoulders and the tapered neck joins the head beneath the jaw. The
chin lift fades out in low poses. Check the front, profile and carried
poses when changing the neck. The 4× texture filter only blends pixels
at the silhouette, leaving opaque facial detail intact.

`sculpt_face` uses the rig's head position and orientation. The brow,
eye corners, nose and half-smile are separate shapes so they turn with
the head. Check animation 134 from the front and both profiles at 2×
after changing them. The face is about 12 pixels wide at 2× zoom and 24 at 4×.

Run from the repository root with the game data in place (no HD character
cache is required). Use the art environment with NumPy, SciPy, Pillow and mathutils
(or bpy), plus a C++ compiler.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-4x"
PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
(cd engine && RH_PEOPLE_DIR="$D/pack" cargo run --release)
```

For a quick standing pose test, pass a fresh directory and animation ID
134 to build.sh. A complete build covers 446 poses in 16 directions.
To make the complete build persistent, back up the remade Characters
directory and run `python3 tools/art/install.py "$D"`. This merges the
replacement frames with other actors sharing the same files.

The per-frame model tag `RH4X` identifies a 4× RGB565 frame. Untagged
legacy packs still use 2×. Set `FIG_SCALE=2` when building to bake the
same sculpt at the previous resolution.

## Memory measurement

From the engine directory on Linux, build `cargo build --release --bin rhshots`
and run `python3 ../tools/art/white_hart/memory.py OLD/pack NEW/pack`.
Each directory should hold only Robin's replacement frames. The measurement
mode keeps the renderer across all 150 draws and skips PNG readback.
Peak RSS includes the SDL software renderer. The HD cache counter includes
colour and shadow texture payloads. It does not measure hardware VRAM.

## Will Scarlet

Set `HERO=will` and use a separate build directory. Will uses the same
lighting and face construction with his own palette, jaw, swept hair,
neckline, leather shoulders and laced tunic.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-will-final"
HERO=will PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

The standing model has 40,080 triangles. The 422 poses cover 6,752 frames. Animation 136 keeps the existing leaf
pile. Check 3 for the front neckline and the back shield, 6 and 10 for
the flail in motion, and 172 and 174 for shield use. Keep the two columns
of three checks aligned with the shield, orange at top left, with a
continuous bright red rim. The flail uses the fitted grip and ball tracks.

### Will Scarlet with MakeHuman

Use `HERO=will_mh` in a fresh directory. The MakeHuman variant shares the
young adult HM08 mesh with Robin. Will has his own jaw, cheek shading,
copper curls, eyebrows and expression. The standing model has 258,126
triangles. Its flail uses nine alternating links and a collared spike
on each iron mount. The shield keeps the existing four-point devices,
with a circular surround and double border.

Build actions `0 3 6 10 54` for a preview of the head, flail and shield.
The original `will` target remains available.

## Lady Marian

Use a dedicated directory for Marian. Her fitted gown dimensions are
stored in `tools/art/marian/shape.npz` alongside her poses.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-marian"
HERO=marian PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

The 376 poses cover 6,016 frames. The standing model has 43,236 triangles.
Animation 136 keeps the existing leaf pile. Check 3 for the necklace and
shoulders, 6 and 10 for the hair and cloak, 52 for the sword, 87 for the
bow and 134 for the closed hood. The embroidery and rear locks follow
the animated cloth surface. The long front locks follow the head and torso.

### Lady Marian with MakeHuman

Use `HERO=marian_mh` in a fresh directory. This variant uses a fitted
HM08 head, swept hair and blue velvet with gold trim. The standing pose
(`3_0`) has 203,294 triangles. The closed hood uses the existing rig.
To reproduce the 928-frame preview, pass `0 3 6 10 52 87 134` after
the output directory in the build command above. See `fit_marian_head.py`
for the CC0 base mesh and targets used to generate `marian_head.npz`.

## Little John

Use the fitted Little John rig and a dedicated output directory.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-john-final"
HERO=john PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

The standing model has 44,620 triangles. The 357 poses cover 5,712 frames.
Animation 136 keeps the existing leaf pile. Check 0 with his arms crossed,
3 for the shoulder slope and collar, and 6 and 10 for the sleeve rolls.
The staff bindings follow the fitted endpoints in both carry and combat.
The carried poses use the shared occlusion mask.

### Little John with MakeHuman

Use `HERO=john_mh` in a fresh directory. The standing model has 194,882
triangles. The head uses Robin's HM08 mesh with a wider jaw, raised cheeks,
swept copper curls and a forked beard. The neck, mantle, sleeves and staff
use the existing Little John rig. Append `0 3 6 10` to the build command
above to render the 44-pose preview.

## Friar Tuck

The habit uses the fitted leg volumes in `tools/art/tuck/robe.npz`.
Build in a dedicated directory.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-tuck-waist"
HERO=tuck PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

The standing model has 42,100 triangles. The 344 poses cover 5,504 frames.
Animation 136 keeps the leaf pile. Check 3 in profile for the front folds
and 6 for knee clearance. The stowed mace angles back from the hip opposite
the flask. Combat uses the fitted weapon endpoints. The closed disguise
keeps the original rig's face inside the hood.

### Friar Tuck with MakeHuman

Use `HERO=tuck_mh` in a fresh directory. The standing pose has 177,420
triangles. The open hood uses a fitted HM08 face with a chestnut tonsure.
The closed disguise, habit, flask and mace retain the existing rig.
Append `0 3 6 10 52` to the build command above for the 56-pose preview.
See `fit_tuck_head.py` for the CC0 source mesh and facial targets.

## Stuteley

Build with the hammer, rope and disguise poses from `tools/art/stuteley`.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-stuteley-relaxed"
HERO=stuteley PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

The standing model has 38,572 triangles and the hammer grip brings it to 41,484. The 371 poses cover 5,936 frames.
Check 3 for the clasp, 6 for the belt coil, 52 for the upright draw, 69 for the swing and
240 for the binding loop. Animation 136 keeps the existing leaf pile.
The standalone painting is in `review/folklore/white-hart-stuteley.png`.

### Stuteley with MakeHuman

Use `HERO=stuteley_mh` in a fresh directory. The standing model has
174,160 triangles. The fitted face, receding hair and pointed beard use
the existing neck and shoulder pose. Append `0 3 6 10 52 69 240` to the
build command above for the 64-pose preview. See `fit_stuteley_head.py`
for the MakeHuman CC0 mesh and targets.

## Merry Men bowman

This costume targets the allied `MerryManBow` actor. The playable
`MerryManA` and the enemy archers use separate rigs.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-bowman"
HERO=bowman PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

The standing mesh has 40,712 triangles. The 235 poses cover 3,760 frames.
Check 3 for the hood and cape, 6 for the quiver and 87–94 for the bow
grip and nock. The carried poses use the shared occlusion mask.
See `review/folklore/white-hart-bowman.png` and `review/folklore/bowman.mp4`.

### Bowman with MakeHuman

Use `HERO=bowman_mh` in a fresh directory. The standing pose has 173,952
triangles. The model uses Robin's HM08 mesh with a shorter jaw, stubble
and dark hair under the hood. The head sits over the shoulders at rest
and follows the shaft during aiming. Append `0 3 6 10 87 88 89 90 91 92 93 94`
to the build command for the 912-frame preview.

## Merry Men quarterstaff fighter

The allied `MerryManStaff` actor shares the forester mesh and clothing
with the bowman. Its own pose bank supplies the two ends of the staff.
The hands close around the shaft only when the grip track reaches it.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-staff"
HERO=staff PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

The standing model has 45,592 triangles. The 225 poses cover 3,600 frames.
Check 3 for the guard, 6 for walking and 65 for the swing. Carried poses
use the shared occlusion mask. See `review/folklore/white-hart-staff.png`
and `review/folklore/staff.mp4`.

Use `HERO=staff_mh` in a fresh directory for the 175,656-triangle variant
with a grizzled beard and a fitted HM08 head based on Stuteley's mesh.
Append `3 6` to preview standing and walking.

## North Star soldier

The blue and ivory sword guard uses Soldier A00. His brass helmet band,
turned boots and four-pointed shield star are part of the mesh. The star
follows the shield curvature. Standing pose 3_0 has 32,412 triangles.
The five other liveries retain their existing packs.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-soldier-v2"
HERO=soldier PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

The full bake renders 366 poses and packs 5,664 frames in 47 banks.
As in the fitted soldier pack, actions 118–121, 127 and 178–179 keep
their 192 existing frames. In pose 36_1 the original frame boxes crop
the lower leg in directions 5–11. Keep the original anchor when checking
this pose. Check the silhouette at rest (3), on patrol (6)
and while drawing the sword (53). See `review/folklore/white-hart-soldier.png`.

Use `HERO=soldier_mh` in a fresh directory for the 167,140-triangle
variant. The fitted face uses Robin's HM08 mesh beneath the existing
helmet and mail coif. Append `3 6` to preview standing and walking.

## North Star archer

Archer00 uses a narrow shoulder span, rounded steel cap, indigo cowl,
gold-edged bracers and a chest star. The standing mesh (0_0) has 32,072
triangles. The bow, arrow and string follow the fitted archer tracks.
Other liveries and the allied bowman use their own packs.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-archer-v2"
HERO=archer PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

The bake renders 374 poses and packs 5,312 frames at 4× in 48 banks.
The exclusion list in ../archer/drop.txt leaves 672 frames untouched.
Inspect 0_0 at rest and 87_5 at full draw. Original frame bounds can
crop the bow in 122, 123 and 206. The final model has a rounder helmet
than the concept painting. See review/folklore/archer-views.png.

Both North Star outfits use north_star.py for mail links, brushed steel,
cloth folds and worn leather. Surface coordinates move with each part.
The archer keeps an oval crown and a close-fitting cowl. The guard's
shield and star scale together about the grip. Compare their silhouettes
in review/folklore/north-star-revised.png.

## North Star crossbowman

Crossbowman00 wears a mail coat, a gold-edged cape with the North Star
clasp, a short beard and a hip case of bolts. The fingers follow the
stock axes. The original crossbow rig supplies the draw and release.
The standing mesh has 41,216 triangles.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-crossbowman"
HERO=crossbowman PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

The 335 poses produce 4,016 replacements in 39 banks. The existing
crossbowman exclusion list preserves 1,344 frames. Placement follows the
one-pixel adjustment for actions 0 and 6 in ../crossbowman/placement.py.
Check 87_15 for aim and 93_2 for release. Frames that exceed the original bounds use
RH4P with an eight-pixel margin on all sides. Rebuild the engine before
loading this pack. Unpadded frames still use RH4X. Review the Nottingham encounter in
review/folklore/crossbowman.mp4.

The crossbow build runs crossbow_motion.py on the staged pose bank
before painting. It filters the 16 reload poses, holds the span of the
shoulders through the turn and carries the aiming posture into recoil.
Shared frames use the same corrected pose. The upright head anchor follows
the torso, with a gradual return to the fitted pose near the ground.
For regression checks, measure head_frame[0] relative to the midpoint
of the original shoulders along the spine. Actions 0, 6, 87 and 93
should each hold at 7.12 model units throughout their cycles.

## North Star spearman

The spearman replaces the blue Guard A00 halberdier (SDHL). His leaf
blade follows the original polearm track. The model keeps the original
attack reach and timing. Art and animation changes have no effect on
combat rules. The standing mesh has 36,960 triangles.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-spearman"
HERO=spearman PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

The build uses the fitted Guard A pose bank in ../guard_a. Check 3_0
at rest, 6 on patrol and 54_1 for both grips. The torso sets the head
anchor while upright. The padded RH4P format protects the helmet and
weapon where the old frame bounds are too small. The 192 frames for
actions 118–121, 127 and 178–179 keep their existing art.

## North Star two-handed knight

The blue foot knight uses Soldier B00 (SDKN). His standing mesh has
39,904 triangles. The four-point star follows the curved breast of the
surcoat and the brass brow follows the head track. Both hands and the
greatsword use the fitted Soldier B pose bank in ../soldier_b.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-knight"
HERO=knight PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

Check 0_0 for the planted sword, 3_0 for the ready stance and 49–50 for
the recovery. RH4P adds room for the helmet and sword where needed.
Actions 118–121, 127 and 178–179 keep their existing art.

The mail uses circular coordinates around the arms and collar. Interpolate
sine and cosine before evaluating the angle to avoid a seam. The collar has
26 links per row and each sleeve has 10. Compare the front and side views
at native sprite size before adjusting pitch or specular highlights.

## Local fitting data

The spearman, knight, Marian and Tuck builds require local fitting results.
A fresh checkout alone cannot bake these four characters. Set RH_FIT_DIR
to the directory containing the following files (default
`~/.cache/robinhood-rs/remake`). Without an explicit override, existing
fits under `tools/art` take precedence.

- Spearman uses `guard_a/poses.npz`
- Knight uses `soldier_b/poses.npz`
- Marian uses `marian/shape.npz`
- Tuck uses `tuck/robe.npz`

Keep these inputs and baked packs local. The engine can run without them.

## North Star lancer

The lancer uses Guard B00 (SDLN). The standing mesh has 38,884 triangles.
The kettle hat has a rolled brass rim, and the mantle has a four-point clasp.
The fist closes around the spear axis. Check 0_0 and 54_1 for the one-handed
and two-handed grips. The lowered boot flexes on the ledge in 36_1.
Action 158 and its aliases show the upper body and shaft above the parapet.

A local Guard B fit is required at `$RH_FIT_DIR/guard_b/poses.npz` or in
the default fitting cache. Run from the repository root.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-lancer"
HERO=lancer PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

## North Star officer

The regular blue officer uses the game's spelling `Officier B00`. The
cloaked officers have a different rig. The standing mesh has 62,550
triangles, including the eyelids, brow ridges and contoured ears. The
game uses 4× baked frames. Compare 0_0 with arms folded, 3_0 standing
guard and 54_1 with sword drawn. The local fit is `officer_b/poses.npz`
under RH_FIT_DIR or the default fitting cache.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-officer"
HERO=officer PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

For the officer's neck, check the local coordinates of the head centre
relative to the chest in the collar frame. They should stay at 0 across,
0.42 forward and 8.44 up. Inspect actions 44, 48 and 49 together. A small
fixed chin tuck through the fall and recovery prevents the face flipping
as the torso rotates past horizontal. The idle turn remains independent.

### MakeHuman officer head

Use `HERO=officer_mh` with a fresh output directory and the same blue
officer fit. Pass `0 3 6 44 48 49` after the directory to sample idle,
walk, knockdown and recovery. All four cloaked uniforms use the same MakeHuman
head by default. The `officer` target retains the original blue officer head.

The shared `officer_head.npz` uses MakeHuman's CC0 HM08 mesh and core
targets. See `fit_officer_head.py` for the pinned source and rebuild steps.
The eye and brow geometry follows the face lift in `human_head.py`.

## North Star cloaked officer

Use a separate build directory for each uniform. All four use the same
cloth fit and animation timing.

| HERO | Character bank | Cloak |
| --- | --- | --- |
| `cloaked` | Officer02 | Amber |
| `cloaked_red` | Officer03 | Crimson |
| `cloaked_black` | Officer04 | Black |
| `cloaked_green` | Officer05 | Forest green |

The model shares the Officier B00
face, collar frame and sword tracks. A 9 by 11 grid of fitted points
drives the cloak. The lining, fur and oak border use coordinates fixed
to the fabric. The arms-crossed model has 74,210 triangles.

The local `officer/poses.npz` fit includes cloth positions and differs
from the regular officer's `officer_b/poses.npz`. Set RH_FIT_DIR to
the parent of the officer directory or use the default fitting cache.
The launcher can use the existing fit. A fresh checkout does not
generate it yet.

```bash
D="$HOME/.cache/robinhood-rs/remake/hart-cloaked"
HERO=cloaked PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" JOBS=10 \
    bash tools/art/white_hart/build.sh "$D"
```

Inspect 0_0 from the rear for the embroidered hem, 54_1 for sword-arm
clearance and 44 through 49 for the collar during falls and recovery.
Each uniform replaces 5,152 frames. The 192 frames for carry and tumble
actions 118–121, 127 and 178–179 keep their existing art.

## MakeHuman Robin study

Use a fresh directory for the partial pack. The normal `robin` build stays
independent of this experiment.

```bash
D=$(mktemp -d)
HERO=robin_mh JOBS=8 PYTHON="$HOME/.cache/robinhood-rs/remake/blender/bin/python" \
    bash tools/art/white_hart/build.sh "$D" 3 6 10 134
```

This sample covers idle, walking and running in 16 directions.
For the full clean-shaven installation omit the action numbers and set
`ROBIN_BEARD=clean DROP=118,119,120,121,178,179` to retain the installed
carried frames and their masks. Use
`RH_PEOPLE_DIR` to point the engine at a private preview directory.
The standing pose 134_0 has 583,084 triangles. The head uses two
subdivision passes on MakeHuman HM08. See `fit_robin_head.py` for the
source revision, target weights and mesh preparation. The final expression,
eyes, brows and swept hair are in `robin_mh.py`. The extended brim uses
the detailed costume from `robin_10x/sculpt.py`.

### Walk cycles

The MakeHuman and cloaked officer builds smooth action 6 during staging.
The staff fighter has its own grip-aware sampler. For the other rigs,
`gait.py` groups walk poses by their sprite IDs in all 16 directions,
including transitions that reference the same images. It fits joint positions
over the loop while penalizing acceleration on the original timeline. Held
frames therefore keep their original duration. The game still uses the same
sprite count and clock.

To check an existing staged build with the art Python environment, run
`python tools/art/white_hart/check_gait.py BUILD_DIR` from the repository
root. Use a build staged with the new sampler, and the same `CHARACTER`
environment value as the build for alternate uniforms. For the staff fighter,
use its dedicated `staff_stride.py` instead.

Use `model.joints(z, '6_0')` for an actual game pose. For a continuous
preview use `model.joints.sample(z, phase)` with the phase in turns,
e.g. `i / 60` for 60 samples. Preview samples follow a periodic curve and
are independent of the bank's holds. Use a fresh directory when rebuilding
to avoid mixing old transition images with new walk poses.

## Gold mounted knight

The gold horse and rider share one sprite in Knight02. Run these commands
from the project root with the art Python environment and a local game copy.

```sh
D=$(mktemp -d)
JOBS=8 OPENBLAS_NUM_THREADS=1 python tools/art/white_hart/mounted_pack.py "$D"
```

Check the packing report for 4,352 frames, zero missing frames and zero
body pixels cut. Run `python tools/art/install.py "$D"` to merge the pack
with the other installed characters. Knight01 and Knight03 keep their
existing designs.

For a separate three-angle walk preview, run
`python tools/art/white_hart/mounted_review.py PREVIEW_DIR` and play
the numbered PNGs at 60 fps. The game uses its own frame durations.
The pack samples 272 poses in 16 directions. Actions that share a sprite
also share its pose, including held frames and reversed transitions.

## Sheriff preview

The court costume uses a local fit at `$RH_FIT_DIR/sheriff/poses.npz`.
The standing and walking actions are ready for review. To render them
without changing the installed character, run from the repository root
with the art Python environment active.

```sh
D=$(mktemp -d)
HERO=sheriff_mh PYTHON=python bash tools/art/white_hart/build.sh "$D" 0 6
```

The Sheriff uses the shared MakeHuman officer head with a new hair and
beard sculpt. The robe and mantle follow the fitted body and legs.
