# Rendering: FACE occlusion masks, shadows, night/fog tint

Status tags as elsewhere: **[obs]** / **[bin]** = read in Game.exe code or verified on data, **[eng]** = engine-only choice, **[inf]** = inferred.
Engine code: `engine/src/occlusion.rs` (pure maths), `engine/src/formats/level.rs` (FACE/DARK parsing),
`engine/src/render.rs` (SDL drawing). Screenshot tool: `engine/src/bin/rhshots.rs`.

## Per-character draw pipeline (`FUN_005bba00`) [obs]

Callers fill a small draw struct (e.g. `FUN_00491570`, the character draw):

| off | field | value for characters |
|---|---|---|
| +0 | frame holder | `+0x54` |
| +4 | u8 | flash/blink state |
| +5 | u8 outline option | `FUN_00546050()+0x17` (options singleton, ctor `FUN_00545bd0` sets 0) |
| +8 | u32 flags | 4 (bit 2: build the selection span list `FUN_005bb640`) |
| +0xc | mask mode | 0; 2 when `*(sprite+0x8c) == 9` |
| +0x10 | u8 apply masks | 1 for characters, 0 for map elements (`FUN_004a9990`) |
| +0x12 | u16 outline colour | `actor+0x94` |
| +0x18 | tint mode | `FUN_004c7d50()`; forced to 0 when `FUN_004e9570(pos, layer)` (feet in a DARK zone) |

Then:
1. unpack the frame to a 16-bit buffer (`FUN_00504cd0`), raw frames with tint (`FUN_005046e0`); paletted
   frames use a pre-tinted palette set (`+0x1c` normal, `+0x2c` tint 1, `+0x3c` tint 2, built by
   `FUN_00506930` → `FUN_00504830`, same arithmetic);
2. if `+0x10`: collect masks (mode 0: `FUN_004ede00`; modes 1/2: `FUN_004ee120`) and apply each one
   (`FUN_005bbf20`, or `FUN_005bc3c0` when the outline option `+5` is set);
3. blit (`FUN_005ec5f0` when `sprite+0x8e == 1`, which the base sprite ctor `FUN_00462010` sets).

## FACE masks (RHmask.cpp) [obs]

Loader `FUN_004fbc30`: `u16 n` × { `u16 layer`, object `FUN_00523b20` (0x90 bytes) read by `FUN_00523df0` }.

```
u8  flags                     // +4. bit0: front polyline, bit1: back polyline, bit4: obstacle list
[flags&1] poly front          // read_poly: u8, u16 n, n×(s16 x, s16 y), u8   → +0x28 (vector at +0x2c)
[flags&2] poly back           //                                               → +0x4c (vector at +0x50)
s16 x, y                      // bound min (+0x8)
s16 w, h                      // size; bound max = (x+w, y+h)
u16 len; u8 data[len]         // +0x20 / +0x24
[flags&0x10] u16 m; u16 obstacle[m]   // WOAW sight-obstacle indices → pointer vector +0x74
                                      // (m == 0 is an error: "VERBOTEN: Obstacle mask with no obstacle")
```
`+0` u8 "enabled" = 1 (ctor). `+0x1c` = max y of the polylines (not used for drawing here).
Registration `FUN_004eda80(mask, layer, 1)`: added to the layer's list (`level+0x3ea4`, 0xc0 per layer) and
to a 64-px grid (`+0x3f80`, 0xa0 per cell, `+0x3e98/+0x3e9a` = grid w/h). Masks with flag bit 1 are also
registered on the special layer index `level+0x3e9c`.

### Mask data encoding [obs, verified on all 3027 masks of the 9 levels]
`h` rows, each `u8 len` + `len` bytes of tokens. Token header `t`: `n = t & 0x7f` bytes of bitmap;
`t & 0x80 == 0` → `n` literal bytes follow; else one byte follows, repeated `n` times. Each bitmap byte is
8 pixels, bit 7 = leftmost. Every row decodes to exactly `ceil(w/8)` bytes; the whole blob is consumed.
Accessor `FUN_00524800(i)` = `data[i]`.

### Which masks hide a character (draw mode 0, `FUN_004ede00`) [obs]
Collect masks from the grid cells covering the sprite rectangle with `(flags & 1) == 1` and enabled
(`FUN_004edcf0(.., 1)`), on the character's layer (`sprite+0xde`). Keep a mask when its bound intersects the
sprite bound (`FUN_00608f10`) **and** `FUN_005243a0(sprite+0x24)` is true:

- `front` is sorted by x. False if `px < front[0].x` or `px > front[last].x`.
- find the first `i ≥ 1` with `front[i].x ≥ px`; `lineY` = linear interpolation between `front[i-1]` and
  `front[i]` (`FUN_00610520`; a flat segment returns its start y);
- behind ⇔ `lineY > py` (strict).

The point at `sprite+0x24` is the character's feet **[bin]**: the walk moves it along the path's ground points and `FUN_005b86b0` compares it with the target point (`0x5b888b..0x5b8892`) (the 3D variant uses `+0x10`).

Mode 2 (`FUN_004ee120`) is for somebody **in the air**: posture `sprite+0x8c` = 9, picked at `0x491c4c`. It uses the masks
with flag bit 1 registered on layer `+0x3e9c`, whatever his own layer, the `back` polyline (`FUN_00524530`), and
the mask's sight obstacles with a height test (`FUN_005246c0`). Mode 1 (the same with 0.1 tolerance) has no caller **[bin]**.
- Posture 9 is set at the end of the take-offs 25, 28, 31, 97 (`0x4970dc`, `0x497424`, `0x4976f0`), from the first tick of 131 / 132
  (`0x496dad`) and in the flights 26, 29, 32, 99 (`0x496c1d..0x496c36`). It ends on the first tick of the landings 27, 30
  (`0x497227`, `0x497575`), 33 and 98 (`0x497835`).
- Also: falls after a blow (`0x483c4f`, `0x48432f`), the fall off Little John's hands (`0x4990c1`), the drop off a ladder
  (`0x47734d`), the whole vault 255 (`0x466838`) and 256 until its key frame (`0x4669eb`, `0x466a45`).
- Engine: `ClimbState::airborne`, `occlusion.rs`.

### Applying a mask (`FUN_005bbf20`) [obs]
Offset = mask (x, y) − frame top-left; the overlap with the frame is clipped. For each covered pixel whose
mask bit is 1, the sprite pixel is replaced with the transparent key (0x07C0 on 16-bit, 0x03E0 on 15-bit).
So the wall is not redrawn: the hidden part of the character is simply not drawn.

Outline variant (`FUN_005bc3c0`, option `+5`): for a covered pixel `x`, with `a = buf[x]`, `b = buf[x+1]`
(the shadow colour counts as transparent), if `x` is not the last covered column and `a != b` and one of
them is transparent, write the outline colour, else transparent. Only horizontal edges are outlined.
Outline colours (`+0x94`): soldiers red RGB(255,0,0), or purple (0x73,0x28,0xcb) when
`(*(a1c)+0x5c) & 8` (`FUN_004a5c30`); script overrides (`FUN_005788a0`): green (0xa5,0xff,0x52),
red, blue (0,0xbe,0xff). Constructors [bin]: civilians blue (0,0xbe,0xff) (`FUN_0046ffe0` `0x4700f7`), VIP
civilians purple (OILE read `0x470574` when `FUN_00470ce0`), PCs green (0xa5,0xff,0x52) (`FUN_0048f280`
`0x48f62a`, from the PC factory `0x4a109f`); soldiers also set `+0x9a` yellow and `+0x9c` (0,0x78,0xff)
(`0x4a5cf4..0x4a5d19`), used by the flashes below **[bin]**. Engine `render::sprite_infos`; allied soldiers are red like the others **[bin]**: `FUN_004a5c30` (soldier constructors `0x4a1c9f`, `0x4a2082`) picks only between red and the armoured purple. The engine exposes the
option as `SceneRenderer::outlines` (default off, like the game's default).

## Shadows [obs]

- Bank frames: the 0x001F key is replaced by the level's *shadow colour* `+0x4aa6` (`FUN_005e3919`; real
  pixels equal to that colour are bumped by +1). Palettes: `FUN_00504b80`.
- `+0x4aa6` is set in `FUN_004c0510` after FOOT: fog (mode 2) RGB(0x55,0x4d,0x5a), night (mode 4) black,
  otherwise RGB(0x2d,0x2d,0x23). (notes/levels.md called this the "ambient colour".)
- Translucent blit `FUN_005ec5f0(src, srect, dst, dpt, key = shadow colour, pct, flags)`: alpha
  `a = (100 − pct) * 256 / 100`; inner loops `FUN_00622028` / `FUN_00622550` (MMX, flags&1 = also skip
  0x07C0): `src == shadow colour` → each RGB565 channel of the destination becomes `c * a >> 8`
  (`pmulhw` with `a << 6` on channels pre-shifted by 10; verified bit by bit); other pixels are copied.
- **Strength [bin]** (`0x4c1807..0x4c1845`): 40 %, in fog 10 %; blipped figures 60 %, in fog 40 %. Engine: `render.rs`.
- `pct = *(DAT_006c0b1c + 0x48)` = **40** (`FUN_00503ba0`) → `a = 153`, i.e. the
  ground under a shadow keeps 153/256 ≈ 60 % of its brightness. The shadow colour itself is never mixed in.
- Characters always use this blit (`+0x8e == 1`). Map elements (`FUN_004a9990`) use it only when their
  FLIM flag byte 0 (`+0xa8`, read in `0x4a9ec0`) is 1; otherwise a plain colour-keyed blit
  (`FUN_005e6440`, DDBLT_KEYSRC) draws the shadow key opaque in the shadow colour. In the shipped data the
  flag-0 elements are effects (butterflies, candles, torches, fires, smoke, chickens) and their frames have
  no shadow pixels, so this has no visible effect.
- `FUN_005eaa40(..., 0x32, 1)` (used when `DAT_006c0714` is set) draws the whole sprite at 50 %: the cheat "Invisibility" of the debug menu (`0x45cc20`), out of a player's reach **[bin]**. `DAT_006c069b`, which would
  switch the tint off, is only ever set to 0 (`0x40a3e5`).

Engine: two passes per frame (colour texture with `Blend`, shadow texture with `Mod` holding 152/255 grey
on shadow pixels, white elsewhere). Pixels are disjoint, so this equals the single original blit up to the
8-bit vs 5/6-bit rounding.

## Night / fog tint [obs]

`FUN_004c7d50`: `+0x4ad0` (mission lighting mode) `== 2` (fog) → tint 2, `== 4` (night) → tint 1, else 0
(also 0 when `DAT_006c069b == 1`). Applied to characters only (map elements and patches come pre-lit from
`Animations/{Day,Fog,Night}`).

`FUN_005046e0(buf, n, keep%, colour)`, per pixel except 0x07C0 and the shadow colour (exact 16-bit math):
```
q = 100 - keep
g = (((c>>5 & 0x3e)*keep)/100 + ((col>>5 & 0x3e)*q)/100) * 0x20 & 0x7c0   // green loses its LSB
r = (((c>>11)*keep)/100 + ((col>>11)*q)/100) * 0x800
b = (((c & 0x1f)*keep)/100 + ((col & 0x1f)*q)/100) & 0x1f
```
- tint 1 (night): keep 50 %, colour `FUN_005ef320(0, 30, 60)` = 0x00E7 (dark blue);
- tint 2 (fog): keep 60 %, colour 0xFFFF (white).

**DARK zones** (`FUN_004ebab0`): `u16 n` × {`u16 layer`, poly, `u32 modeMask`}; object type `0x4000`,
only registered when `modeMask & mode`. `FUN_004e9570(pos, layer)` returns true when the point is inside
one; then the character's tint is cancelled [bin]. Despite the tag name these are *lit* areas: almost all have
modes = 4 (night) [data], so at night a character inside one is drawn untinted. Overlaid on the night backdrops the
polygons sit on lantern-lit ground and lit gateways and alleys (H05, H02) [data].

## Engine implementation

- `level.rs`: `FaceMask` (+ `row_bits`, `is_behind`), `DarkZone`, `polyline_above`, `point_in_poly`.
- `occlusion.rs`: `tint_pixel`, `tint_for_mode`, `shadow_color`, `darken`, `DecodedMask`, `masks_hiding`,
  `in_lit_zone`, `apply_mask` (+ outline), with unit tests for each formula.
- `render.rs`: per-sprite style (element soft/hard shadow, character, target), layer recovered by matching
  SCOT/actor positions; masks/tint evaluated per tick at the walker's current feet; masked frames cached
  by position. `SceneRenderer::{outlines, occlusion, lighting, transparent_shadows}` and
  `DrawOptions::{overlay, labels, transparent_shadows, alpha_fov}` toggles (all 3 Options graphics
  checkboxes — `transparent_shadows`, `alpha_fov`, and `display_outlines` — are wired live at startup,
  mission load, and `Command::ApplySettings`; disabling `transparent_shadows` draws soft shadows opaque
  in the level's shadow colour `+0x4aa6`, and disabling `alpha_fov` renders enemy FOV cones in
  `ai/overlay.rs` as non-blended wireframes with mid-range arc and center sight line). The debug overlay
  (F1) also draws mask rectangles (dark purple), front polylines (light purple) and active DARK zones (yellow).
- **Seam-free tiled backdrops & filtering (`render.rs`)**:
  - Backdrop 1024×1024 tiles are uploaded with a 1-pixel neighboring/clamped border (`(w+2)×(h+2)` in
    `Nearest`/`Linear`, or `(2w+4)×(2h+4)` with a 2-texel border in `Sharp2x`) and blitted with exact
    shared rounded corner coordinates (`p0 = cam.to_screen(r.x, r.y)`, `p1 = cam.to_screen(r.x + r.w, r.y + r.h)`)
    and `src = Some(tile.src)`, eliminating 1px black horizontal/vertical seams and bilinear edge bleed at
    fractional camera positions/zooms.
  - `UpscaleMode::{Nearest, Linear, Sharp2x}` (default `Linear`, live-switchable via
    `SceneRenderer::set_upscale_mode` / `SceneRenderer::upscale_mode`): `Linear` enables GPU bilinear
    filtering plus transparent-pixel RGB color bleed on sprites (`a == 0` copies nearest opaque neighbor RGB
    to prevent dark silhouette halos); `Sharp2x` applies CPU 2× EPX / Scale2x edge-preserving upscaling on
    backdrop tiles and sprite frames before `ScaleMode::Linear`.
  - `Camera::clamp` adds comfortable overscroll padding (`pad = min(view * 0.35, map * 0.45)`) when the
    viewport is smaller than the map (centering cleanly when larger) so map corners and edges can be scrolled
    toward the center of the view.
  - `draw_accessible_overlay(canvas, scene, cam, selected)` draws walkable `STAT` areas tinted by live
    BFS reachability for the lead selected hero (cyan/emerald reachable, muted amber unreachable,
    red hole outlines). Both the search and link colours use the planner’s `NavMesh::is_link_open` and
    `Caps::allows`, including PC locks and picking skill (`0x51abe0` **[bin]**). Search also checks
    `Caps::can_enter` in each direction. Door links are green when usable, red when blocked. H01
    gate 20 stays red after the west tower opens because StartUp locks it with #186. The floor in
    front stays green. #191 only affects mouse picking. Lifts/ladders are cyan and jumps gold. (The whole overlay is the engine's own.)
    A boost blocked from the selected side is red with an arrow in the open direction.
    Mounting Little John's hands enables the ascent. A reachable wall can be green while
    the direct ascent is red if there is a detour.
- `bin/rhshots.rs`: before/after/outline screenshots (`rhshots OUT MISSION[@X,Y]...`).
  `--script --time 1,4.5,8` runs the mission script and shoots at each time (s); `--use HERO:TARGET@T`,
  `--put WHO:X,Y@T` and `--walk WHO:X,Y@T` stage events (e.g. Little John kicking EmbTut's `rocher_b1`).

## Far zoom and readability from afar [eng]

Engine extra, not original parity: the player can play from higher up.

- **Zoom range** (`main.rs`): `MIN_ZOOM = 0.3` .. `MAX_ZOOM = 2.0` (the remade art's own size; it was 3.0 until 2026-12-26), missions
  start at `DEFAULT_ZOOM = 0.6` (`--zoom` overrides). `zoom_range` never lets the view zoom out
  further than the zoom at which the whole level fills `LEVEL_FIT_SHARE = 0.8` of the window on its
  tighter axis (a ~10 % border all round; capped at 1, so tiny levels never force a zoom-in).
  While zooming out, each axis on which the level has become smaller

  than the window eases to the centred position with the zoom (`recentre_small_level`, finished on
  the last zoom step), since the wheel zooms about the cursor; panning afterwards still has the
  overscroll padding below.
  the camera on a point (`camera_on`: mission start, jump to hero) also centres any axis on which the
  level is smaller than the window (`Camera::centre_small_axes`).
  Views the game sets (mission start, script camera) stay inside the map (`Camera::keep_inside`), apart from the
  height of the hero bar at the bottom **[eng]**; only the player scrolls past the edge.
  `Camera::clamp`: the overscroll
  padding is `OVERSCROLL_SHARE = 0.35` of the window on each axis, in screen pixels, at every zoom
  (R42 had shrunk it to `0.35 · min(zoom, 1)`, which made edge play cramped — the map edge could
  not be pulled out from under the HUD bar). The allowed range `[-pad, map - view + pad]` is
  centred on the centred map, so an axis that exactly fits at the zoom floor (or a level a little
  smaller than the window) can still be nudged by the padding left over; only a level under
  `1 - 2·0.35 = 30 %` of the window is locked centred. Options "Zoom: classic"
  (`MenuSettings::wide_zoom = false`) restores the old 0.75 floor. The zoom (and camera) is saved
  with the mission as before (`cam_zoom`), clamped to the range on load.
- **Smooth zoom**: wheel / `+` `-` / HUD zoom towers / bound Zoom keys set a goal
  (`Session::zoom_by`, step ×1.12); `Session::step_zoom` eases toward it every frame
  (`1 - e^(-18·dt)`, ≈150 ms per notch) keeping the map point under the cursor (wheel) or the view
  centre fixed (`set_zoom`). `0` goes to the default zoom, pressed there to 1:1.
- **Filtering**: backdrop tiles and sprite frames use ScaleMode::Linear. Zoom < 1 uses bilinear minification. SDL3’s 2D renderer has no

  mipmaps; at 0.4 bilinear skips texels, which reads fine in stills but can shimmer slightly while
  scrolling; only below 1:1, which the original does not have. FACE masks and outlines are baked into the frame textures, so they stay
  aligned at fractional zooms. Tiles share rounded corners to avoid seams.

- **Screen-space markers** **[eng]**: `Camera::marker_scale() = max(zoom, MARKER_MIN_SCALE = 0.8)` sizes the selection
  ellipses (doubled to a 2-px ring when zoomed out). Icons over the map (KO stars, `?` / `!`, parchment, informers'
  eye, QuickAction icons) keep their size on screen at every zoom; their bottom edge stays at the same place over the
  head (`Camera::icon_y`). Below 0.8× they are drawn over everything, else right after their character.
- A character showing the parchment (`PICC 0xdd`) shows no `?` / `!`: both sit at the same spot **[eng]**.
- **Outline of hidden heroes and enemies** (`SceneRenderer::occluded_outlines`, on with the "Display
  outlines" option, enabled by default): animated tree canopies (bank frames 8793-8864, 8866-8929,

  8994-9057, e.g. 424×337 / 140×241 swaying leaves) are drawn with every other leaf pixel clear (a
  50 % checker) **[obs: data]**, y-sorted over characters behind them like any element, and FACE
  masks additionally clear the hidden part; Game.exe draws the same ghost (its only aid is the
  sparse horizontal-edge outline of FACE-hidden pixels, `FUN_005bc3c0`). Bilinear minification at
  far zoom blends the checker into the leaves, so the engine adds, for its own far zoom: an enemy soldier
  (`ActorKind::Soldier`, not ally, not blipped, not dead) whose body is ≥ `OCCLUDED_SHARE = 40 %`
  hidden — by his FACE masks or by opaque pixels of elements / patches / carts drawn after him; a
  sample counts as hidden when it or its right neighbour is covered, so a full canopy checker counts
  as 100 % (`hidden_share`) — gets a ring around his whole silhouette in his outline colour (red, or
  purple for armoured / VIP) with one dark edge pixel, drawn over everything but the bow
  targets (`BOW_TARGET`), at 190/255 opacity (`HIDDEN_ENEMY_ALPHA`), down to half that when more than six show. The ring is
  `ring_width(zoom) = clamp(round(1.6 / zoom), 1, 4)` sprite pixels (≈1.6–2 screen px from 0.4× to
  2×). Heroes get the same ring in green, and
  their own uncut frame at 190/255 opacity under it (`VEILED_HERO_ALPHA`), so one sees who it is and what he does; not in ambush, where his portrait shows. Bodies and ring textures are cached
  per bank frame.
- **Hover ring**: below zoom 1, the character the cursor would act on gets a thin ring (red hostile,
  white otherwise), using the same pick as the click (`draw_hover_ring`).
- **Off-screen heroes**: selected heroes outside the view get a green arrow on the view edge (above
  the HUD tray) pointing at them (`draw_offscreen_hero_arrows`, `edge_arrow`).
- **Enemy vision**: holding Display field of vision (LAlt, keyset slot 25) already shows every cone
  while held; the HUD eye button toggles them. Cones only: state names, meter bars and goal lines belong
  to the F1 debug overlay.

## Knock-out stars ("titbits", `RHtitbit.cpp`) [obs unless tagged]

The tutorial (`H01`): "The size of the stars over the victim's head indicates how long it will be before
he comes to."

- Titbit manager: ctor `FUN_005c2240` (global `DAT_006c10e8`, sprite at `+4` built by `FUN_005b5890(0)`),
  list of 0x38-byte entries at `+0x24`; `FUN_005c2ec0(pos, ?, type, actor, …)` posts an entry; the draw
  loop `FUN_005c73e0` (called from the level draw `FUN_004d0a10`) renders each through `FUN_005c3fc0`
  (switch on the type). Serialized by `FUN_005c3a60` ("RHTitbits").
- The KO-meter setter `FUN_00471c00`, when the meter rises above 69 and the KO flag `+0x1ce` is set, calls
  `FUN_005c2ec0(.., 0, 1, actor, 0, 0, 0, -1)`: a **type-1** titbit attached to the actor.
- Type 1 in `FUN_005c3fc0`: drawn only for humans (`type & 7 == 4`) whose current action
  (`+0x134` → `+0x24`) is 0x30, 0x6c or 0x73 (`FUN_0047ac60`; 0x30 = 48 = lying on the back). Group =
  `min(meter / 50, 4) + 1`, frame = entry `+0x10`; centred (half the frame size, `0.5`) on the actor's
  head point from `FUN_00478e50` (for lying postures 3 / 0x11 / 0x12: a point of the current frame, z + 5)
  shifted 10 px up.
- The titbit sprite's 0x26 groups are filled by `FUN_005c2570` from `DEFAULT.RES` (`DAT_006c1840`):
  group 0 and 1 `PICC 0x0d`, 2 `0x0c`, 3 `0x0b`, 4 `0x0a`, 5 `0x09`, 6 `0x10`, … 0x1a..0x25 `0x11c..0x127`.
  `PICC 0x09..0x0d` are 10-frame rings of 30×27 stars, `0x0d` the smallest, `0x09` the largest [data].
- So meter < 50 → `0x0d` (tiny), 50..99 → `0x0c`, 100..149 → `0x0b`, 150..199 → `0x0a`, ≥ 200 → `0x09`.

- Head point `FUN_00478e50` [bin] (not a per-frame hotspot): for a non-rider it is `FUN_00478c20`, the
  3-D feet `sprite+0x10` `(x, y, z)` raised by posture `sprite+0x8c`: 1/4/5/6/9/0xb/0xe/0xf/0x15/0x17/0x18
  standing `z + 45` (`+60` when vfunc `+0xf4`, a rider), 8/10/0x14/0x16 crouched `z + 25`, 0x10 `z + 85`,
  0x13 `z + 45` shifted 40 along the facing; lying 3/0xc/0xd/0x11/0x12 `z + 5` (shifted along the facing
  table `0x6ae494`). `FUN_00478e50` overrides lying 3/0x11/0x12 with the **current `.rhs` group `point`**:
  `FUN_005bdd30(sprite+0x184)` = in-memory group `+8` (loader `FUN_005bfef0` stores the file `point` there
  as a float pair; `FUN_005bb180` zeroes it for built groups), added to the canvas origin `sprite+0x1c`,
  with `z + 5` added to both y and z, so on screen head = canvas origin + point [bin]. Data: only the lying
  anims 48 (0x30) and 0x6c carry a point; it lies on an ellipse 24 × 11 px around the anchor, opposite the
  facing (e.g. `Guard A00` 48: dir 0 → (0, +11), dir 4 → (−24, 0)); every other group's point equals the
  anchor (150,150) or is (0,0) [data]. Riders: feet − 10·facing, `z + 65`.
- Titbit placement (`FUN_005c3fc0` cases 1 and 2/0xd/0xe): sprite top-left `+0x1c` =
  `(head.x, head.y − head.z − 10) − 0.5 · frame size`, i.e. centred 10 px above the projected head [bin].
- Titbit frame timing [bin]: `FUN_005c2570` builds the groups with frame duration `2`
  (`FUN_005bb180(group, frames, n, 2, 0, ..)`); each draw calls `FUN_005b7f60` → `FUN_005b7820` mode 0
  (tick + 1; next frame when tick > duration), so a frame lasts **3 ticks**; the counters are kept in the
  entry (`+0x10` frame, `+0x12` tick); the KO entry starts on `rand() % frames`; the freeze flag (`engine+0x4d84`, native #139)
  freezes them. One draw per 40 ms tick [bin]: `FUN_0050f710` runs one update and one render per frame
  and busy-waits each frame up to 0x28 = 40 ms (`notes/animation.md` §1).

Engine: `render::ko_star_picc`, `ko_star_targets` (NPCs and heroes in `KnockedOut`, not carried or
hidden), `HeadMarks`. Titbits are centred
`TITBIT_ABOVE_HEAD` = 10 px above `Scene::head_point` (`Sprite::head_point_at`): lying (KO, dead, tied)
→ canvas origin + group point; the engine holds the fall anim 44 (its last frame is the 48 pose), whose
groups have no point, so the point of anim 48 (else 0x6c) with the same facing is used, where the original's stars are too. **[bin]**:
the type-1 titbit is drawn only while the current action is 0x30 / 0x6c / 0x73 (`FUN_0047ac60`) = KO_LIE 48 /
KO_LIE_SWORD 108 / KO_LIE_BOW 115, not during the fall (`render::ko_lying_pose`); no
authored point → feet − 5; crouched mover → feet − 25; else feet − 45 (exhaustion titbit) [bin]. Frame
step every 3 ticks [bin], phase offset by sprite index instead of `rand()` (just as arbitrary to the eye). Tied bodies have no stars **[bin]**: a tied body's
action is the tie pose 219, which `FUN_0047ac60` does not accept (`render::ko_star_targets` skips `tied`).

### The other marks of `RHtitbit.cpp` [bin]
Every caller of `FUN_005c2ec0`, by type (jump table `0x5c7168`):

| Type | Art | What |
|---|---|---|
| 1, 2, 4 | above | knock-out stars, exhaustion, sleeping Z |
| 3, 0x11 | `PICC 0x10` | orders of a QuickAction → [actions](actions.md) |
| 7, 11 | `PICC 0x21` | splashes → Options animation toggles |
| 9 | | soldiers' `!` and `?` → [ai](ai.md) |
| 10 | `PICC 0xf9` | red cross on the point a shield bearer was told to hold (`0x495680`), while he is selected and the shield is up (`0x499cad`) |
| 12 | `PICC 0xd0` frame 7 | ghost of Little John at the take-off of a jump up that needs his hands, while the pointer is on it and the jumper is not on them (`0x4cc753..0x4cc849`); 70 %, ten ticks on, ten off (`0x5c68c8`) |
| 13 | `PICC 0xdc` | flies round a soldier hit by an apple, 1500 ticks (`0x4a5810`) |
| 14 | `PICC 0xdd` | parchment with `!` over whoever holds a scroll (`0x48ec59`, #233) |
| 15 | `PICC 0xfa` | portrait of a hero nobody can see: ambush postures 0x15 / 0x16 (`0x4a1505`, `0x4a155a`), posture 0x17 (`0x576618`); frame by name, centred 74 px over the feet in 0x15, else 35 (`0x5c40f7`) |
| 16 | `PIC 0x11c` + kind | Sherwood: what a hero standing in a workplace will make (`PC+0x5f0`), centred 24 px over the head; not while the team is picked (`0x5c47bf`) |

13 and 14 are centred 10 px over the head and hidden with the dead, stunned and netted (`0x4860b0`). Engine: `render::state_icons`,
`Highlights::{held_spots, boost}`, `Scene::boost_spot`, `ui::workplaces::work_icons`. Marks over heads
are drawn right after their character (depth + 0.01, `0x5c33a5`), so who stands in front covers them; zoomed out, where the
engine enlarges them, they go on top of everything **[eng]**. Engine: `render::HeadMarks`, `draw_scene`.

### Outlines and building highlight [bin]
- The image `0x5bb850` (2 px left and right of each run, colour `actor+0x94`) comes from the frame before the FACE masks
  are cut out (`0x5bbbba`, `0x5bbc7d`): no outline is ever hidden by a wall. Heroes' are drawn after all sprites (`0x4d12b5` →
  `FUN_004913f0`), others' right after their own sprite (`0x486d62..0x486ea9`), so what is in front covers them.
- **Under the cursor** (`+0x92`, cleared after each draw), 100 %: only a character the cursor acts on: conscious soldier
  (`0x4a51f3`), payable beggar (`0x470ff2`), scroll carrier (`0x48c3b3`), a body to search / tie / carry (`0x48c40f`, `0x48c460`,
  `0x48c4a1`) or revive (`0x4838b5`), a downed teammate, Little John's hands (`0x490e82`, `0x490ee2`), and targets an
  armed action accepts (`0x4dd6fe`, `0x4dd87a`, `0x4ddcd7`). Not a hero one would merely select.
- **Newly selected hero** (`0x491570`): fades 100 → 40 % over 20 ticks (`+0x484`, `0x48f681`), then stops.
- **House door** (action 0x132): the same fade for the hero and the body on his shoulder → [movement](movement.md).
- **Bodies in a house**: while a hero is in it, its dead and knocked-out show as a 100 % outline (`0x57ec6d`, `0x57ec80`,
  `0x486bb6`); the living never do.
- **House with a selected hero in it** (`0x4d0cf5..0x4d0d57` → `0x57eb80`): every active door polygon filled
  RGB(0, 0x60, 0xd0) at 0x60 / 256, once per hero, over the ground scenery and under all sorted sprites.
- **Soldiers**: blue (`+0x9c`) at 100 % while on guard, action 0x4d (`0x476891`); a yellow flash (`+0x9a`), the same fade, when he
  starts a blow at a hero (`0x43e8f5..0x43e900`), not for a counter-blow (`0x442190`).
- **Targets**: red (`0x4bad32`), drawn at `0x4a8703`, only under an armed bow that can shoot them (`0x4dd7ee`).
- **Captor**: the portrait of a captive hero, while the pointer is on it, outlines who holds them (`0x5d83ce..0x5d83fc`).
- **Never**: bonuses, scrolls and objects on the ground. The cursor sets their `+0x92` (`0x4b2a11`), but their draws (`0x4b2b60`,
  `0x4b7040`, `0x4ba580`) never read it.
- Engine: `highlight.rs`, `SceneRenderer::{highlights, draw_outline}`. The hover ring when zoomed out belongs to the far zoom.

### Zones filled under the cursor [bin]
`0x4d0d5d..0x4d0fd1`, on the ground under all sorted sprites; `0x57d260` needs more than two points.
- **Door**: an open door's zone (`0x57eb80`) RGB(0, 0x60, 0xd0) at 0x60 / 256; a house door fills all doors of the house.
- **Jump zone** the selected jumper can use: RGB(0xa5, 0xff, 0x50) at 0x40 / 256.
- **Patch** with a zone of its own (H01's 10; Leicester 0, 5, 6, 13; York 6, 7, 8) and its doors: the same blue, right after its element
  (`0x4a8670..0x4a8701`, `0x4d1226..0x4d123d`), not while it plays. Pick `0x4debf0`; cursor `0x4cc3d3` / `0x4cc970`; click → its point
  `+0x140` (`0x4ccd8c..0x4ccdb4`).
- **"Go behind house" held** (`0x4da7a0`): all of them at once.
- Engine: `Highlights::{pointed, fills}`; what is pointed at is what the cursor and the click mean (`tests/clicks.rs`).

### Climbers and the ledge masks [data + bin]
- Mask mode 2 (`FUN_004ee120`) is **not** the climbing state: posture 9 (`sprite+0x8c`) is being in the air; the climbs set 4, 5, 1 and 10 (`0x465ae2`, `0x465a4d`, `0x46661f`) [bin]. Climbers use mode 0 like
  everybody else.
- Game.exe changes area/layer (element 0x127) only *after* the get-off / mount anims (22 / 24 / 36 / 37,
  pull-up 27) [bin: element order in `FUN_0046a000`, `FUN_00469770`, `FUN_0049dbc0`]. On lincoln the
  wall get-off 22 frames 4..8 are drawn at the doorway; tested from the doorway, the ledge masks of
  *both* layers (196 / 206 for wall link 40, 198 for link 42) cover 60–83 % of the frame (the hero
  vanished for ~10 ticks); tested from the hang point 60 px below, none do [data].
- The mask test takes `sprite+0x24`, the position the executors set, and the actor's layer `+0xde` (`0x5bbc55..0x5bbc7d`):
  22 key frame → doorway, 24 key frame → shaft point (`0x465b06`), 36 first tick → doorway (`0x46655a`), 37 end → shaft
  point (`0x466633`) **[bin]**.
- Engine: the same. The battlements hide him until a mount (24 / 37) or get-off (22 / 36) ends, ~10 ticks: he
  rises from behind the parapet. No layer, depth or mask mode in Game.exe spares him **[bin + data; not seen running]**.

### Cutaway patches (H01 drawbridge tower) [bin + data]
Bug: on lincoln a hero entering the gate tower's room vanished, and the room was only visible
while he was away. The room interior is painted in the backdrop. The closed front wall is a
single-group `TUPO` patch (`Lincoln - Patch01`, anim flags `[1, 0, 0]`). The zone script
`ZP01TourPtLevis` calls `ActivatePatch(5)` when a PC enters. The engine had both patch rules
reversed:
- **Sprite** [bin]: the patch anim bytes `[a0, a1, a2]` are loaded into `+8/+9/+10` (`FUN_0054eea0`).
  - Inactive: the patch is drawn with group 148 (`0x94`) iff `a0`; otherwise the element's
    visibility flag `+0x12` is 0, and `FUN_004a9990` skips elements with `+0x12 == 0`.
  - `ActivatePatch` (`0x550150`): if `a1`, it shows and plays group 149 (`0x95`) and the patch goes
    active when that anim finishes. Otherwise it sets `+0x12 = 0` (hidden) and goes active at once
    (`FUN_00550070`).
  - Active: the patch is drawn with group 150 (`0x96`) iff `a2`, else it stays hidden.
  - Deactivation shows 148 again iff `a0`.
  - Data, all levels: `a[i] == 1` exactly when the `.rhs` object has group `148 + i`. Every
    single-group patch is `[1, 0, 0]`, i.e. it is the *closed* state, drawn while inactive and
    removed by activation.
- **FACE masks / WOAW obstacles** [bin]: `FUN_0054fe50(on)` sets the patch's first lists (`+0x20`
  cells, `+0x68` obstacles; the engine's `cells_on` / `obs_on`) to `!on`, and the second lists
  (`+0x44` / `+0x8c`, `cells_off` / `obs_off`) to `on`. The loader likewise sets the first lists
  to 1 and the second to 0. So the first lists are the inactive set.
  - Patch01: mask (2,23) is on while closed; (2,24)/(2,25) are on once open.
  - Patch08: sight obstacle 462 blocks while inactive; 463 blocks once active.
- Engine (`world/patches.rs`, `recompute_masks_and_obstacles` / `apply_sprite`):
  - Single-group patches are now shown while inactive and hidden while active, and the lists are
    swapped as above.
  - Multi-group patches: 149 plays once, then group 150 if `a2`; otherwise the element
    is hidden, but patches with `flags[1]` (`patch+7`) first paint 149's last frame into the
    backdrop (`FUN_0054fc40(1)`), so a lowered drawbridge stays. The engine keeps that frame and
    draws such "baked" patches before every sorted sprite (`PatchSystem::baked_sprites`), so
    characters always pass over them. The delayed `active` flag is `PatchState::opening`. See
    notes/world-objects.md §4.
- Probe, lincoln, every walk area (hero frame at 12 px steps, enabled masks only):
  - Before the fix, area 19 (the tower room) was 100 % hidden, with the patch active as well as
    inactive. After it, the room is hidden ≥ 95 % while the patch is inactive (correct: closed
    tower) and on average 25 % (parapet) once the cutaway is open.

### Nottingham prison doors

- **[obs]** The daylight prison entrance (e.g. H12 and S01) is gate 82 at (574,2229).
  The iron door belongs to TUPO 7 (`prison02`), the wood to TUPO 6 (`prison02_porte`, gate 83).
  The latter is a separate door inside the prison. H02 uses the same geometry at night. Cutting
  away 7 exposes 6. Each needs its own activation and animation state.
- **[obs]** The closed iron and wood frames in `notpatch.rhs` are Day 5064/5065 (S01, H12),
  Fog 13691/13692 (H09), and Night 16973/16974 (H02). H07 has a Custom1 backdrop and
  falls back to Day patches. The night cell door is warm in the torch-lit interior.
  Its lighting is in the art. Applying the character tint again would darken it twice.
  Reproduce the cutaway with `rhshots OUT H02_Not_EC@592,2185 --patch 7`.
  For the castle overlay use `rhshots OUT S01_Not_VL@720,1440 --walk-from 671,1520 --cursor 655,1398`
  with and without `--unlock`.
- **[bin]** Neither prison patch has a depth polyline, so both are movers of the draw order (below): element world y
  = y + anchor.y + z (`0x5b6838..0x5b685e`; the exterior: 1912 + 100 + 180 = 2192), between the cell door (2180) and
  the street-side approach (2241).

### Sherwood treehouse draw order
- [obs] Feet-y order plus per-layer FACE masks hide ground actors (area 2) under the deck (area 3, layer 2). Deck actors draw above trunk and ground. Rope bridge: area 6, layer 4. Ladder: area 1.

### Draw order each frame [bin] (`draw_order.rs`)
- `FUN_004d8460` sorts the elements into lists: type 1 at z = 0 → flat list `+0x49b8`, painted first in load order
  (`0x4d0c7a`); with a depth polyline → line list `+0x4998`, sorted once at start by the line's min y `+0xf8`
  (`0x4c37bd`, `0x4a9f4c..0x4aa00c`); everything else, characters included → movers `+0x49d8`.
- `FUN_004d1d00` (`0x4d113b`, every frame) sorts the movers by depth `sprite+0x1c4` (`0x462a30`, ties by id) and puts
  each before the first line element it is behind (`0x4aa980`: feet above the polyline). Drawn at `0x4d116d` (vtable
  `+0x24`). The layer plays no part: only the FACE masks use it.
- Depth = **world** y = screen y + height (`0x55f290`), so a man on a wall counts from the ground below him. A carried
  or attached body takes its bearer's ± epsilon (`0x5bd560`).
- BOOM targets with a polyline (`0x4bb97c`) belong to the line list too (`0x4d8535`), the others are movers. Only four
  shipped ones have clearly sloped lines (archer blinds in Croisement01 / 02, up to 165 px).

### Masks cut the view cones [bin]
Flag `0x04` (2,870 of the 3,027 masks; 259 have it without a `front` line) is what a mask needs to hide the
ground under an enemy's view cone. The cone builder `FUN_0058ec60` (from the sight tick's `FUN_0058e7f0`,
`0x487c9b`) takes, for every layer the cone reaches, the enabled masks with `flags & 4` intersecting the cone's box
(`FUN_004ee470` → `FUN_004edcf0(.., 4)`). `FUN_0058f200` / `FUN_0058f6b0` write each one's **layer number** into
the cone bitmap, which `FUN_0058fe30` fills with `0xFF` first. The blitters (`0x58c960` and siblings) then draw a
floor pixel only where that byte, signed, is below the floor's layer (`[floor +0x15a]`). So a mask hides the floors
of its own layer **and of the layers under it**, never a higher floor. No `front` test: the mask's whole bitmap
counts.

Engine: `ai/overlay/cones.rs` (`masked_rows`, `unmasked`) does the same on its strips, sampling the pixel row under
each 2-px strip, with "reaches" taken as the layers of the sight-clipped strips and overlapping masks keeping the
highest layer, which is the last one the original writes (floors sorted by layer, `0x58e52f..0x58e6fc`). `rhshots --cones` shows it. A guard inside a
closed building has no visible cone: the walls and roof are painted over its floor.

## Head point of riders [bin]
`FUN_00478c20`: standing postures (1, 4, 5, 6, 9, 0xb, 0xe, 0xf, 0x15, 0x17, 0x18) add `z + 60` when
`vfunc +0xf4` (rider) is true, else `z + 45`. Engine: `scene::HEAD_Z_RIDER`, `Scene::head_point` reads
`NpcCombat::rider`. Posture 0x10 (Robin on Little John's hands, `0x478cbf`: `z + 85`, `[0x677b44]`) and
0x13 (archer bent over a parapet, `0x478d6d`: the facing vector `FUN_004135b0` → `FUN_005fcd40(dir +0xd8,
0.5736)` scaled by 40.0 and added to x/y, then `z + 45`) [bin]. Engine: `scene::HeadPose` (`OnHands`,
`Bent(dir)`), `HEAD_Z_ON_HANDS`, `HEAD_BENT_AHEAD` (via `items::dir_offset`). `Scene::head_point` takes
`OnHands` for the leg-up rider in `Mount` / `OnHands` / `GetOff` (posture 0x10 is set at anim 128, `0x4981dd`; the
get-off 129 keeps it until `FUN_005b8050` returns 3, the animation's end, `0x498404` → `0x498416`: `FUN_0046bcf0(1, 0)`) [bin] and `Bent` for `npc_bent` archers.

## Options animation toggles [bin]
`RHGraphicConfig` serializes bytes `+0, +1, +3, +2`, then the resolution `+4` (`0x51ba00`), all on by default but `+2`
(`0x51b9a0`). The menu builds its rows with `TEXT [0x2f + i]` (`0x52cc76`) and stores them at `0x52cee0..0x52cf66`:

| Row | `TEXT` | Byte | Read by |
|---|---|---|---|
| 0 | 47 alpha field of vision | `+2`, inverted | view cones (`0x4c02e7`, `0x4c16e3`) |
| 1 | 48 transparent shadows | `+1` | element `+0x8e` (`0x462a90`): off, shadows are solid in the shadow colour |
| 2 | 49 effect animations | `+3` | `FUN_005c2ec0` (`0x5c2ef0`) posts no titbit 5, 6 or 7 |
| 3 | 50 background animations | `+0` | `FUN_004aa930` |

- **Background animations** off: an element is not drawn at all when it has no patch (`+0xac`), z = 0 and no `+0xd0` flag. `+0xd0`
  marks what the level needs: torches, candles, fires, flags, trees. So rivers, bubbles, smoke go; animals and butterflies
  (z > 0) stay and move [data]. Engine: `Scene::scenery_off`.
- **Effect animations** off: walkers make no splashes, nothing else changes.
  - Titbit 7, the splash (`0x5b8c7c..0x5b8cc3`): on water (surface 5) every third stride longer than 2 px puts `DEFAULT.RES PICC 0x21`
    at the feet, one frame a tick (`0x5c7cdc`), frames 1–6 seen, depth y + 0.01, never masked. The blit `0x623f10` takes each
    pixel's own blue as its opacity.
  - Titbits 5 and 6 never appear: 5's condition cannot hold (`0x4ab28d`), 6 has no poster.
  - Titbit 11, an arrow or stone falling into water (`0x4b871e`), has the same art and ignores the option.
  - Engine: `Scene::{effect_animations, splashes}`.

## HD backgrounds (optional AI-upscaled backdrops) [eng]
Not in Game.exe. Options → *HD scenery and menus* (`MenuSettings::hd_backgrounds`, `settings.toml` v7, default
off) draws the level backdrop from a 2× upscaled pack that the player builds locally with `rhhdpack`
(README). Character packs have their own switch below. Map elements, patches, carts and scenery animations come from the
same sprite packs as characters (`--characters scenery`) but follow this option.

**What is "the background"** [data + code]. A level backdrop is one opaque RGB565 image per lighting mode,
`Levels/<ModeDir>/<level>.map` (`formats/backdrop.rs`: `u16 w, u16 h, u32 codec (2 = bzip2, 1 = zlib),
u32 size`, then the stream; `GameData::backdrop_path` falls back to `Day/`, then `Levels/`). Night, fog
and `Custom1` are separate pre-lit files, not a tint: the night/fog tint applies to character sprites only
(`occlusion::tint_pixel`). There is no alpha and no separate top layer: what hides characters behind
scenery are the FACE masks, 1-bit bitmaps in backdrop coordinates that *cut the character sprite*
(`apply_mask`) so the backdrop shows through. So only the `.map` needs upscaling, and masks stay exact
(they never get resampled). 20 `.map` files, 1408×960 to 3136×2318, 110.7 Mpx in all.

**Pack** (`hdpack.rs`): `<root>/<ModeDir>/<stem>/` (root `$RH_HD_DIR`, else `<data_dir>/hd`), with
`manifest.txt` (version, source `Day/Lincoln.map`, its CRC-32 + size, size, scale 2, tile 1024, border 2,
model) and `tile_CC_RR.png` (8-bit RGB). The tiles are the renderer's 1024-px grid, each `2w+4 × 2h+4`:
the tile ×2 plus 2 texels (1 source px) of real neighbours per side, for seam-free bilinear filtering. A
manifest whose CRC/size/layout/version differs is stale: the engine ignores it, `rhhdpack` rebuilds it.

**Build** (`bin/rhhdpack.rs`): per tile, crop with a 32-px margin of real neighbours (edge-replicated at
the map border), run Real-ESRGAN ncnn-vulkan `realesrgan-x4plus` (×4; its `-s 2` with this model writes
the top-left quarter of the ×4 result, so it is not used), box-filter ×4 → ×2, colour-fix, cut. One
upscaler run per backdrop on a work folder; finished tiles are skipped (resumable), interrupted model
outputs are reused. Upscaler from `--upscaler` / `$RH_UPSCALER` / `PATH`, models from `--models` /
`$RH_UPSCALER_MODELS` / `<exe dir>/models`, with a download hint when missing.
- *Colour fix*: x4plus darkens and re-contrasts (H01 view: mean RGB 88/71/43 → 79/65/38, about −10 %).
  `color_fix` adds `upsample(blur(orig) − blur(down(hd)))` (box blur r 4, twice, bilinear up): the
  model's detail stays, the original's local colour comes back (original vs HD after the fix: H01
  88.4/71.0/42.5 vs 88.7/71.2/42.8; Sherwood 104.6/74.7/27.2 vs 104.9/74.9/27.4; night Sherwood
  43.4/31.5/14.4 vs 43.5/31.6/14.6). Pack version 2.
- *Grain* (`--detail`, default 1): the same step also adds `detail · (orig − down(hd))` without its low
  frequencies, i.e. the fine texture x4plus took for noise. At 1 the result averages to the original. The value is
  part of the stored model name, so another one rebuilds the pack.
  Done twice: one pass is spread between pixels and falls short of the finest detail.
- *Texture* (`--texture`, default 0.45, `bin/rhhdpack/texture.rs`): grain finer than the original's pixels. Where the
  result's finest detail is weaker than 0.45 × the original's own (3×3 high-pass, mean over 7×7 original pixels), the
  shortfall is filled with 16-px patches of the original's detail from the same spot at half size. Sharp edges and plain
  surfaces stay. Share of the textured area below 0.4 × the original, before → after: backdrops
  6.2 → 2.5 %, scenery 8.1 → 3.6 %, characters 8.0 → 4.7 %, interface 15.2 → 6.8 %. From 0.6 a weave shows. Cutscenes are
  left out: their finest detail is mostly compression noise.
- *Seams*: the 2 border columns of a tile against the first 2 of its neighbour differ by 0.5 % mean
  (≈1.3/255), against 4.3 % between ordinary adjacent columns: invisible at zoom 2.

- Timings (Intel Iris Xe, Vulkan): Lincoln Day 2944×2176, 9 tiles: 527–557 s, 47.6 MB; Sherwood Day
  1920×1088, 4 tiles: 176–211 s, 14.7 MB; Night sherwood: 186 s, 11 MB. ≈11 kpx/s and ≈7.25 bytes/px:
  all 20 backdrops ≈ 2.7 h and ≈ 770 MB. Decoding a 2052² tile takes ≈60 ms (9 tiles in 0.28 s on 2
  threads).

**Engine** (`render/hd.rs`, `SceneRenderer::set_hd_backgrounds`): the pack opens per scene (CRC of the
`.map`); tiles are requested when within half a tile of the view, decoded on 2 worker threads, uploaded
(XRGB8888, ≤ 2 per frame) and drawn into the *same* screen rectangle as the original tile with
`src` = the texel rectangle inside the border, so world coordinates, picking and collision are untouched.
Use HD only at `cam.zoom > 1`. Tiles still loading, missing or above

`SDL_PROP_RENDERER_MAX_TEXTURE_SIZE_NUMBER` draw the original. Memory: 4 bytes per texel, only tiles that
came near the view (full Lincoln 98 MB, Nottingham ≈ 130 MB; one 2052² tile 16.8 MB); turning the option
off frees them. `rhshots ... --hd ROOT` writes `<mission>_hd.png` next to the other shots.

**Open**: x4plus renders foliage slightly "painterly"; no mipmaps, so the pack is not used
below zoom 1.

## HD characters [eng]

Options → Graphics → *HD characters* (`hd_characters`, settings v8, default off) controls
local sprite packs independently of the backdrop. Use `rhhdpack --characters heroes`,
`--characters all` or a comma-separated list of stems such as `"RobinHood,Guard A00,Blip00"`.
The six heroes are RobinHood, LittleJohn, LadyMarian, Friar Tuck, Stuteley and WillScarlet.
`all` scans every object and group in the 117 files under `DATA/Characters/`, including
silhouettes, accessories and bonuses. `scenery` scans `DATA/Animations/{Day,Fog,Night}`: map elements,
building patches, carts and targets (17,794 frames, 192 source Mpx, 253 atlas Mpx, 320 MB). Selection is
by unique bank ID. At drawing time elements, patches and carts follow *HD backgrounds* (`set_hd_scenery`);
targets, scrolls and bonuses follow *HD characters*.

**Build** (`bin/rhhdpack/characters.rs`). Decode with the original RGB565 bank decoder.
Pack rows tallest first in atlases up to 1024² source pixels. Grow solid colours six pixels
into transparent and shadow areas, including the padding around each frame. Only this RGB
image reaches the upscaler. The external path uses the same x4plus, box reduction to 2×
and local colour correction as the backdrop builder. `--upscaler builtin` uses separable
Catmull-Rom at 2× for testing without a model. Independently apply Scale2x to the three
labels (empty, shadow, solid) so every texel has exactly one class. Restore the two keys
and nudge any accidental key in solid RGB565 output by one blue step.

**Batch** (`--batch DIR`, characters and backdrops). No local model: each source image goes to
`DIR/in/WxH-CRC32.png`, and its 2× result is read from `DIR/out/MODEL/` under the same name.
`tools/colab/upscale.py` fills `out` on a Colab GPU with the PyTorch x4plus weights and the same
box reduction; colour correction, masks and packing stay local. A character group is stored
only when all its atlases are back, because a partial group would be packed differently next time.
A Colab T4 does about 0.17 source Mpx/s. Measured for everything (x4plus,
`--detail 1`): 2,845 character atlases took about 4 h and 5 units; the packs are 4.4 GB in all (characters and scenery
2.3 GB, cutscenes 0.85 GB, backdrops and interface the rest).

**Storage** (`hdcharacters.rs`). Each `<root>/Characters/NNNNN.rhc` covers 128 consecutive
IDs, numbered by integer division. The `RHCHAR01` header precedes a sparse table of
128 entries, four little-endian u32 values each (CRC-32 of decoded source dimensions
and pixels, model/settings tag, offset, byte length). Each pose is an independent zlib
stream of 2× keyed RGB565. The builder replaces one group atomically, preserving other
selections. Reruns skip matching entries. A different model name, scale, colour correction
setting, source CRC or format version triggers rebuilding. An interruption costs at most
the group being built. No upscaled art is part of the repository.

**People made from scratch** [eng]. The same files, holding only the remade frames, lie in `<data_dir>/remade/Characters`
(`$RH_PEOPLE_DIR/Characters`): about 6 KB a frame, too much for the program itself. They belong to "Remade textures", come
before the HD pack's frames and are drawn at every zoom, unlike those. Robin is made by `tools/art/robin`.

**Rendering** (`render/characters.rs`). At zoom > 1, read just a visible character or target's
pose on first use. Validate against the original frame and bound decompression by its
dimensions. Missing, stale or unreadable poses use the normal renderer. Cache misses and
textures for this scene until disabled, evicting least recently used textures in batches
at 192 MiB or 4096 placements. Both resolutions use the same destination rectangle, tint,
lit-zone check and shadow passes. Each FACE mask bit covers 2×2 texels and the outline
test looks one map pixel to the right at either resolution. The coverage tests, hover
outlines, pick tests and simulation continue to use the original bank. Hidden enemies
still draw their Blip00 pose, with the original shadow factor.

**Scale and timings** (GOG data, release build, local temporary storage). Frame totals
count each bank ID once. Atlas pixels include padding and unused row space.

| Selection | Frames | Source Mpx | Atlas Mpx | Built-in elapsed | Built-in disk | Estimated x4plus |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| RobinHood + Guard A00 | 12,209 | 36.53 | 60.91 | 11.38 s | 78.3 MB | 1.5 h |
| Six heroes | 37,062 | 81.94 | 144.00 | 13.62 s | 210.6 MB | 3.6 h |
| All Characters | 387,013 | 921.27 | 1,591.78 | ~2.5–5 min | ~2.0–2.4 GB | 40 h |
| Whole bank, hypothetical | 404,855 | 1,113.80 | 1,844.53 | ~3–6 min | ~2.4–2.9 GB | 47 h |

The two measured runs spent 6.76 s and 7.30 s in the built-in scaler (9.0 and
19.7 million atlas pixels/s). Repeating the first took 0.13 s with zero frames rebuilt.
The last two rows extrapolate elapsed time by atlas area and disk by source area.
Compression varies with coverage and texture detail. AI output size and quality are
unmeasured. No Vulkan upscaler was installed for this test. The x4plus column projects
the backdrop Iris Xe rate of 11 kpx/s onto padded atlas area. Model startup per atlas
and differences between GPUs can materially change these estimates.

## Remade textures [eng]

Options → Game → *Remade textures* (`remade_art`, settings v11, on), `render/remade.rs`. Needs no pack and works at every zoom.

- **Sherwood** [data]: the backdrop has bare, partly unfinished trunks and the canopies are opaque `shertree.rhs` elements, 9 frames played to
  and fro. All six, `Arbre01`–`06` (bank 5554, 5563, 5572, 5581, 5590, 5599), are drawn from one new RGBA picture each (`engine/art/remade/quilted/`), 2× the
  first frame's size, on the first frame's rectangle: the original's per-frame corner shifts are taken back out. Sway:
  `mesh()` bends it on the GPU, 12-px cells, up to `SWAY` = 1.6 px, nothing at the trunk, so one texture does for all
  frames (bending on the CPU cost ~50 ms per crown and frame). Loaded with the scene, about 18 MB. Halved to the original's size at zoom ≤ 1.
  Depth, picking, hidden-character outlines and coverage tests still use the original frame.
- **Crossroads** [data]: the 25 `Treecr0N` canopies clear every other pixel (50 % checker) over a canopy that is *also*
  painted in the backdrop. On a map in `GROUNDS` (`render/remade/ground.rs`: all three crossroads, and Sherwood by day and, for the epilogue, by night: `NAME-night`) the whole backdrop is a new
  2× picture (half size at zoom ≤ 1; it goes before an HD pack), and the canopies are cut from it along the sprites' outlines.
  Each is bent by the wind twice, opaque on the ground and 50 % at the sprite's depth, so leaves never show double. Still
  sprites that match the backdrop (a trunk before the characters) are cut anew as well. ~0.2 s when the map loads.
  Leaves that hang over moving water (`Riviere`) are drawn again after it.
  Elsewhere `smooth_checker` averages each pixel half and half with its four
  neighbours: exactly even 50 % opacity, same colour and see-through, no dots. Any element frame that `is_checkered`
  gets it, HD packs' too.
- **Props** [data]: 104 pictures by bank frame (`render/remade/props.rs`, `art/remade/props/`) for the crossroads' bushes with
  hidden archers, `hole`, `hiding Pc`, nets (`piegeNNh`, and `g` once sprung), `buche` and `rocher`: the still states only, the bushes
  in all frames. `*_ombre` and `hidden archer03o` are copies of the old ground, darkened [data]: their brightness against the
  backdrop, smoothed over 1.5 px, becomes black with opacity over the new one, made when a frame is first drawn.
  The camp fire (`5708`–`5727`) had the old ground in its frames; the new one is see-through.
- **Calm water and flat shade** (`render/remade/calm.rs`): on maps without a new ground, the water sprites (`eau`, `riviere`,
  `flotte`) and the backdrop lose the steps of 16-bit colour where they have next to no marks of their own (contrast within 4 px, for
  backdrops and for water in fog much less than for other water, as walls, grass and weeds in fog have little more than the steps;
  in the dark the limits shrink with the light, or the weeds of Nottingham's night pond would go). All done when a town
  loads, on several threads.
- **What moves** (`render/remade/moving.rs`) [data]: signs, targets, torches, braziers, cages, windmills, woodpeckers, flags, carts, rolling logs, falling rocks, and 3,900 frames of butterflies, hens, cows and their flies, ducks, pigs, pigeons, frogs and crows,
  from the HD pack if it has them (even with *HD scenery* off), outline softened (`soften_edges`); else the original's. Where a
  town has only daylight animals (Nottingham's cow, York's crows) the original draws them so in fog and at night too; here they get
  the people's tint.
- **People's shadows** and the dark silhouettes of those not seen yet are smoothed at 2× (`characters::smooth_shadow`).
- **Pickups and targets** [data]: 33 sheets, 549 frames (`render/remade/pickups.rs`, `art/remade/pickups/`, made by
  `tools/art/pickups.py`): `BONUS_*`, `RELIC_*` and `TG_BowTarget`, on every map. Found by bank frame alone and read when first
  drawn, so what is dropped or thrown later has them too. The frames turn on the spot by 22.5° (the shield by 11.25°), seen from 30°
  above, with the shadow straight below. Of the shield's 92 frames the file plays 58921–58952 (number 1); 58953–59012 are
  numbers 2 to 5, 15 frames each, at the angles of frames 7 to 21. 6061 is an empty frame. Shadows lie in the same
  sheet and are drawn first, as dark as `upload_frame` makes the original's.
- **Running water** (`render/remade/water.rs`, `engine/art/remade/water/`, made by `tools/art/make_water.py`) [data]: the maps' `Riviere`
  sprites, 2 on Croisement03 (5 frames of 3 ticks) and 10 in Sherwood (10 frames of 1 tick), are opaque pieces of the
  backdrop's water with stones left out; Croisement01 and 02 have no water. Drawn instead, at the sprites' own depth: the
  new ground's painted water, three copies drifting along a stream map (16-px mesh, texture coordinates move), each fading in and
  out with a third of a life between them. With sin² fades their shares add up to 1 and the shares' squares to 1/2, so
  neither light nor sharpness pulses; the picture has its fine detail raised to make up for the mixing. Calm water (≤ 14 px/s)
  lives 2.4 s, rapids (to 52 px/s, about the original's foam) 0.6 s in a second set. Then the still ground, clear where water shows.
  The time is the scene tick's. With all of Sherwood's stream in
  view a frame costs about 0.1–0.15 ms more (`--bench`, zoom 1), half of that at zoom 2; the map loads about 15 MB of textures more.
- **Painted towns** (`TOWNS` in `render/remade/ground.rs`; Derby, 1920×2752: Str02 by day, H03 in fog, S04 at night; York, 3136×2318: S05, Str03, H10; Lincoln, 2944×2176: H01, Str01, H05; Leicester, 3136×1984: H04 by day, S02 at night, never in fog; Nottingham, 2304×3520: S01 and H12 by day, H09 in fog, H02 at night, H07 `Custom1`). One picture by day.
    `Custom1` is the day with a stall, banners and targets in the castle [data]: two small pictures laid over it (`THINGS`).
  - *Fog and night* (`render/remade/relight.rs`): from the two original backdrops, over about 3 px around each spot, how the light, its contrast and the
    strength of colour change; the painting gets the same (`gain`, `tint`, `lift`, on a grid of half the original's size). A plain ratio left
    the walls in fog as harsh as by day. What the fit does not explain (lamps, lit doors) is added on top; where the original shows something else altogether
    [data: Derby's main gate is broken, with a ram before it, by day alone] its own pixels are used.
  - *Sprites* (`render/remade/facing.rs`): Derby's four patches, two drawbridges and their targets, candles and fires. All have a rim or square of the
    old backdrop [data], within one step of 16-bit colour: there the painting shows. The rest is the HD pack's frame (else the original's) in the
    original's light over a few pixels, with its harshest edges held back. The big ones (walls, the rooms behind
    them, water) are made in the background from the load on, the rest when first drawn. With shadow or checker in it, a frame stays the original's.
    By night, dark walls and planks come that close to the old ground by chance, and the lit room behind showed through. So
    walls (`Patch…`, and what has a single frame, as Nottingham's `chateau` and `prison02`) count as old ground only where they are exactly that, and drawbridges and winches too, but where every
    frame of several has a pixel [data: Leicester's west bridge has a piece of moat with it] (`exact`).
  - *Closed buildings* (`render/remade/closed.rs`): 26 walls and roofs that hide a room have a painting of their own, by day, and so do three
    rooms that lie open as a sprite over a closed building [data: York's `Patch01`, Lincoln's `Patch05` and `Patch09`]. The sprite
    gives its outline, and where it repeats the old ground the town's painting shows, open or closed. In fog and at night the painting changes as that sprite differs from the day's
    of the same place, by the same fit as the ground: the bank has the frames of every mission.
  - *Water* (York's 17 `flotte`, 8 frames each; Lincoln's stream, 15 `Riviere` of 6; Leicester's, 4 of 9 or 10, and 21 rising bubbles, `bulles`): the painting, plus how the frame differs from the mean of its animation (rings, ripples, the ice's edge), plus
    how that mean differs from the old backdrop where it does so clearly [data: the floes of the castle's moat are in the sprites alone]. Taken from
    the backdrop directly, the sprites' 16-bit grain and the seams between them would show on the painting.
    Leicester's `riviere_b3` is the turning mill wheel [data] and is drawn as a wall is (`WHEEL`).
    *Smoke* (`fumee`, 9 frames, whole squares of old ground with the smoke over it [data]) veils the painting: over a few pixels, how much of the old
    backdrop's contrast the frame lets through, and the light it adds. The HD pack's frames of it are dotted.
  - Cost: Derby 9.7 MB in the program and about 105 MB of textures, York 16.7 and about 145, Lincoln 16.0 and about 125, Leicester 16.2 and about 120, Nottingham 21.4 and about 160, and up to 60 more once all its water was seen.
    Frame times as with the old backdrop.
- **Loading** (`render/remade/ahead.rs`: half the cores, 2 to 8 threads; nested `spread_out` / `for_all` inside `Ahead` workers stay
  serial so background threads do not oversubscribe the render thread). The town ground JPEGs have a restart marker after every 32 rows
  of blocks (256 px = 128 original rows, matching `relight::BAND`). By day, each band is unpacked and halved while still in cache
  (`Rgb::decode_and_halve`); for fog and night, band decoding overlaps with loading the day `.map` and relighting round-robin
  `(band, span)` tasks (`decode_relight_and_halve`, using single-pass `blur`, inlined halving, and per-thread scratch buffers so no
  whole-map `Relight` table is kept in memory), halving each band as its last span finishes. Relit grounds (`.rhg`, 2× RGB only,
  lossless 8-pixel block delta per band, halved on load; day towns unpack straight from JPEG) and town facings (`.rhf`, lossless QOI
  RGBA per frame) are cached under `$XDG_CACHE_HOME/robinhood/remade-v2` (`render/remade/cache.rs`), keyed by art bytes, overlays,
  original backdrops, and format version, CRC32-checked on read, written in the background, and pruned oldest-first to stay within
  512 MiB (about 25 MB for day towns and 73–91 MB for relit towns). `Facings` skips building sites when every big frame is cached;
  on a cold miss it builds sites in parallel, orders currently active frames ahead of inactive patch states in `Ahead` (> 2,000 px),
  and streams finished frames to one background QOI encoder thread. Small/medium facings upload both zoom levels together on first draw
  while very large ones (`≥ 16,000` original px) upload only the zoom level drawn. 2× ground tiles use a 512×512 grid at zoom > 1 and
  1024×1024 at zoom ≤ 1 so every backdrop texture is at most 1026×1026 (4.2 MB); visible tiles upload when needed, idle frames
  pre-upload one tile (preferring the other zoom level in view so crossing zoom 1 does not burst), and each pixel level is dropped once
  all its tiles are uploaded. In `ui/icons.rs`, in-mission HUD and scroll sheets are unpacked before menu and campaign sheets.
  On `08fa4f5` vs `perf-start` (5 alternating runs, `--bench-seconds 0.04`, load 0.5–6.0): first-visit startup is at or faster than
  `main` (512 vs 505 ms day, 694–729 vs 715–776 ms night; empty cache 608 vs 615 ms day, 842–881 vs 847–946 ms night), warm startup
  drops to 377–409 ms (vs 231–234 ms before the remake), and peak RSS drops from 608–703 MB to 586–665 MB cold / 413–475 MB warm.
  Over 6 s and 15 s play (`--bench`), median frame times match `main` (0.25–0.39 ms, `textures p50 = 0`), while `scene` max drops from
  8.3–15.8 ms to 5.4–13.2 ms cold and 3.5–7.2 ms warm.
  People made from scratch need nothing of the kind: a frame of Robin is read and made in 1 ms (1.2 at most).
- **Leaves** over the original's backdrops of the towns were tried twice before these were painted (branches `remake-town-trees`,
  `remake-town-trees-2`): sharp close by, but harsher than the original beside its walls. Their fine detail alone now replaces the painter's large, star-shaped leaves
  in Leicester and Nottingham (`tools/art/town_leaves.py`).
- **Interface**: `TextSystem::set_remade` swaps the 11 bitmap fonts for `text/lettering.rs`: outlines (New Rocker, Pirata
  One) filled 4 × 4 finer, in the original's line height, capital height, average width and row colours. Tails and accents
  that leave the line are pressed together; the centring height is that of the new capitals, so labels sit in the middle of
  buttons. `BitmapFont::scaled` draws them anew instead of enlarging, and `Ui::scaled` uses its 2× layer. The parchment is
  cut to length, not stretched; new pictures are `REMADE` in `ui/paint.rs`.
- **Small pictures** (`ui/icons.rs`, `art/remade/ui/`, made by `tools/art/make_ui.py`): `UiTextures::picture` takes the new picture
  of an id and slot when there is one of the original's size; so everything drawn through `Ui::image` gets it, marks over heads
  too, and the pictures in message scrolls (`Level.res`, ids from `0xf4240`; slots marked `RAW`). Colour-blind cursors are the new ones remapped (`CB_CURSOR`, a bit of the id: slots are frame numbers, up to 127 in
  `PICC 0x36`). The sheets, up to 100 ms each, are unpacked in the
  background when the program starts (`load_ahead`, about 100 MB): on first sight each made one long frame. On the campaign map the shields
  and the crossroads' arrows are drawn anew and the armies march on new arrows, free of the old map they were painted on
  (`tools/art/campaign.py`); glow and shine follow the new outline. Splashes and the QuickAction ghost (`marks`, in
  `set_mark_art`) are twice as fine; a new splash brings its opacity instead of taking it from its blue. Not replaced:
  the minimap, the title picture, the credits, the menu column and what is drawn as lines (circles).
- `rhshots OUT MISSION --map --remade` draws whole maps and lists every sprite, `new` or `old`, with its place and frame.
- Try other pictures: `RH_REMADE_DIR=DIR`; `rhshots ... --remade` writes `<mission>_remade.png`.

## HD interface and cutscenes [eng]

Both follow the `hd_backgrounds` setting (Options → Graphics → *HD scenery and menus*).

**Interface** (`hdinterface.rs`, `bin/rhhdpack/interface.rs`, `rhhdpack --interface`). 1,099 distinct images: every
picture of `DEFAULT.RES` and `Level.res`, `*.pak` / `*.sxt` / `*.min`, and the 11 bitmap fonts. One file each,
`<root>/Interface/WxH-CRC32.rhi` (CRC of the original RGBA): magic, model tag, zlib of 2× RGBA. Colours grow into the
see-through parts before the model, opacity is Scale2x of the original's. Of a font only the opacity goes through the
model, each glyph apart on a sheet; its metrics stay the original's.
`Ui::scaled` draws the enlarged UI into a layer of the logical size; with a pack that layer has 2× the pixels
(render scale 2), so layouts, hit boxes and source rectangles are unchanged and `Tex::k` gives the texels per pixel.
At UI size 1× the layer is not used and the original art is drawn. The loading screen uses the pack at any size.
Cursor marks, splashes and marks over heads drawn in the map stay original.

**Cutscenes** (`video/hd.rs`, `tools/colab/video.py`). `<root>/Cinematics/NAME.rhm`: source length, frame count and
size, offsets, then one 1280×640 JPEG per frame (`zune-jpeg`). Sound and timing still come from the `.vid`; another
file length or frame count makes the pack ignored.

## Frame profiler and benchmark [eng]

`RH_PROFILE=1` (or `rhviewer --profile`) prints one line per second and a summary on exit: frame
time and the loop's stages (events, update, draw = scene + world markers + HUD, `scene` =
`SceneRenderer::draw`, `ui`, `flush` = `SDL_FlushRenderer`, `present`) as p50 / p95 / max, plus
the scene renderer's texture copies, texture creations and upload bytes per frame. The last line
is `PROFILE key=value ...` for scripts. `RH_PROFILE=sync` adds a 1x1 read-back after the flush
(`gpu-sync`), which waits for the GPU.

`rhviewer --bench MISSION [--bench-seconds 20] [--render-driver vulkan|opengl|opengles2|gpu|software]`
plays the mission in the real window with vsync off, default options, the opening dialogue
skipped and a fixed 60 Hz step, while the camera runs a figure-eight over the map and swings the
zoom three times over its range; then it prints the summary and exits. `--bench-overlays` turns
the enemy view cones and the accessible-areas overlay on with every hero selected.
`--bench-shot OUT.png` saves 8 read-backs over the sweep (`OUT-1.png` .. `OUT-8.png`): with
`--seed N` two builds give byte-identical frames when they draw the same pixels, which checks a
renderer change on the GPU path itself. Profiling knobs: `RH_PROFILE_SCENE_REPEAT=N` draws the
scene N times per frame (its cost then stands out of the fixed per-frame overhead),
`RH_BENCH_ZOOM=Z` holds the zoom.

Outlines, zone fills, marks and walkers stepping round each other against `00eb275` (H12, Str03; offscreen software GL,
`--bench-overlays`, all heroes selected): scene 0.15 → 0.17 ms and 0.22 → 0.28 ms of a ~5 ms frame. The step round
others costs ~0.1 ms of a 40 ms tick (about 0.05 to gather, 0.02 to bend). A whole `rhsmoke` tick in a fight on a busy
machine: H12 0.8 → 1.1 ms, Str03 1.2 to 1.5 → 1.8 to 2.1 ms, mostly `Ai::perceive_foes`, which looks every tick at every
enemy while a soldier is alert.

Findings (i5-1235U / Iris Xe, Hyprland, 1280x720, Dec 2026):

- With OpenGL (SDL's default here) or GLES2 a frame costs ~0.35-0.5 ms (p50), 0.5-1 ms (p95).
  Most of it is fixed: `present` + `flush` (driver), then the HUD (text layout per frame). The
  scene's CPU side is 0.01-0.05 ms; its GPU side is ~0.1 ms, ~0.3-0.45 ms zoomed out (bilinear
  minification of the backdrop tiles, no mipmaps). Vulkan and `gpu` cost ~1.3-1.6 ms per frame
  (Vulkan's flush, `gpu`'s present), software ~9-14 ms: keep SDL's default.
- Software renderer: ~35 % of a frame is the HUD's unscaled RLE alpha blits, ~40 % linear
  stretching of the scene; a copy that is partly off screen is first scaled whole into a
  temporary surface (`SDL_render_sw.c`), so zoomed-in tiles cost far more than what shows.
- The accessible-areas overlay adds ~1 ms (thousands of one-row rects, then SDL GL's
  client-side vertex arrays in the flush); the enemy view cones ~0.3 ms.

The engine's optional **Stronger shadows** setting uses a 115/255 (~45 % brightness, 55 % shadow)
modulation for translucent sprite shadows instead of the default 152/255 approximation of 153/256
(~60 % brightness, 40 % shadow). It applies to both character (including blipped silhouettes) and
translucent map-element/target shadow pixels and is part of the texture cache key. It is an extra of the engine, off by default.
