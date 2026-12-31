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

Run from the repository root with the game data and HD character cache in
place. Use the art environment with NumPy, SciPy, Pillow and mathutils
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
