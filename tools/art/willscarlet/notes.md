# Will Scarlet

Standing frame 0, group 3, opaque bounds including gear, width × height in native pixels. Front 31 × 53, profile 21 × 52, rear 31 × 52.

Short fair hair, red tunic over darker sleeves, brown hose and red boots. A flail hangs from his left hand. A red shield sits diagonally across his back.

Sprite samples in lit and shaded areas — hair #E7BA6B, face #EFCB84, shoulder #A51418, tunic #840400, hose #632C08, boots #9C1418, flail head #D6D3CE, shield #BD0400 with #E77518.

The face, neckline, sleeve layers, flail links and shield markings are interpretations. The orange patches do not establish a heraldic design.

## Corrections by the player (2026-12-26), checked on the sprite: these overrule painted.png
The shield is CHECKERED: large squares, red and orange by turns, along the shield's own axis: 2 columns, 3 rows (orange upper left, orange middle right, orange lower left; the others red), straight edges. The red squares seem to carry a small paler motif in the middle (look at more frames). Not irregular patches. See ../show/clues.png.
The shield also has a BORDER (player, 2026-12-26; confirmed on the sprite): plain bright red rim, about 2 native px, all round; the checks lie inside it and the orange squares never touch the shield's edge.
Shield light (2026-12-26, compared on close.png): MIRRORED in ours. In the sprite the shield's outside is BRIGHT in directions 0-4 (first row and start of the second) and DARK, brownish red, in directions 13-14, half dark in 15. Ours is dark in 2-3 and bright in 13-15. Fix the shield's face normals / lighting before the final render of all animations. Chest and shoulders still slightly too wide seen from the front (directions 6-10).

## Review of the full render (2026-12-26 22:10, main thread): standing and walk approved, FIGHTS NOT
Packed and compared with the original (tools: ../people/pack_fig.py packs, ../people/worst.py draws original beside packed; overlap.txt lists every entry, worst first).
1. In all fight poses (49-110 group, 170, 172, 244) the CHEST is twisted 60-90 degrees and leans wrongly: facing us (dir 8) the original shows a frontal chest with both shoulders, low wide stance, legs apart; ours is turned aside with narrow, almost closed legs. Facing right (dir 4) the original's shield hangs on his back seen nearly edge-on or sloping back; ours shows it flat to the camera. Refit these with the shoulder line taken from the seeds of Robin / Guisbourne (../guisbourne/raw has good fight poses for the same animation numbers), and a wider stance; the shield stays strapped to the back, in the plane of the shoulder blades.
2. 255 (all frames), 256_8-9, 49_1-3, 128_0: broken, upside down or folded. Climbing/hanging poses: feet below, hands up. Redo from Robin's poses of the same number.
3. 136: the leaf pile must be the game's own colours, orange-gold as in the original, ours is far too dark. (Robin's pile in ../robin is right: reuse.)
4. Hair a little warmer and darker: #C89650 rather than pale straw.
Aim: mean overlap at least 0.65 for every fight entry. Then repack and look at worst.py again before saying it is done.

## Review by the main thread (2026-12-27 04:15), painted set: poses now mostly right (judge.py sample of 53: median 0.43)
To do before installing:
1. SHIELD: the player asked for a BORDER; it is not visible. Add a clear plain red rim, about 1.5 original pixels wide, all round. The squares stand upright along the shield's own axis in the original (yellow top left, red top right, then swapped); ours look turned into diamonds. Fewer scratches.
2. HAIR: ours is spotted like a leopard. The original is smooth pale straw, brighter on the crown, with a short tail down the neck.
3. Trunk: more of the original's black creases and shaded side; keep the yellow bands on the upper arms and the purple lining of cape/shield visible (they are missing in most views).
4. Poses to repair: 220_4 (two heads/ball at the chest: a hand or the flail ball sits on the chest), 0_0 has a similar pale ball at the collar, 27_7, 120_2, 137_0, 172_4, 41_3, 176_1. Judge ALL pictures, not a sample.
