# Open items

One place for what the engine still does not do, or does only approximately. Details live in the linked
notes; keep this list in sync when an item is closed or found.

## Gameplay not modelled
- None known.

## Approximate (inferred values)
- None left. No `[inf]` is left in the code. Engine-only choices are tagged `[eng]`, in the AI each with its reason.

## Upgrades queue [eng]
Engine-only improvements over Game.exe, in the order they are being done. Move an item to "done" with its commit.
- In progress: characters made from scratch. The first prototype ("Sorrel", 30 of 142 actions, `RH_ARCHER`) is on branch
  `t3/prototype-original-archer-pipeline`, not merged; next would be a ladder climb, a sword exchange and a paired lift.
- Done (2026-12-26): Robin remade as a 3D figure in all his moves, 7136 frames (`tools/art/robin`; the pack, 38 MB, lies in
  `<data_dir>/remade`, see `notes/rendering.md`; it is not part of the repository or a release yet). In work the same way:
  Little John, the soldiers with shields (one figure, six colours), Robin in town clothes, Tuck, Marian, Will, Stuteley,
  the archer and the crossbowman.
- Done (2026-12-27): Guisbourne, second version, 5216 frames (`tools/art/guisbourne`). The first looked too cartoonish in the game: flat
  colours, and poses that only matched in outline. Way of working for every figure now, all in `tools/art`: `paint.py` (folds, grime, dark
  creases; tones from the original's own pixels), `judge.py` (compares colours: ~0.33 good, 0.47 and more broken), `refit.py` (finds a pose
  again), `all.sh` (paints and packs), `side.py` (beside the original), `install.py`. The C++ helpers are built to `.so` next to them.
  Left to the original pictures: his animations 118-121, 127, 158-160, 178 and 179 (carried, curled up, bow and kneel).
- Towns painted at twice the size: Derby, York, Lincoln, Leicester and Nottingham: all done.
  Of what lies over them as sprites, 18 closed buildings are painted (`engine/art/remade/closed`). Open: York's church (`Patch01`) is the other
  way round, its sprite shows the room OPEN, and the painter delivered the closed church again; it stays the original's. Not painted yet
  either, by how much they stand out: Lincoln `Patch05` (open keep, too large for one crop), Leicester `Patch04` and `05`, Lincoln `Patch09`
  (open stairs), Nottingham `prison`, Lincoln `Patch04` and `01`, Derby `Patch04`, Nottingham `patch_herse`, York `Patch02`.
- Waiting (the computer was overloaded): trees of the towns, third try (branch `remake-town-trees-3`).
- Checked (2026-12-25) with the finished HD pack: upscaled characters sit well on the remade ground of Sherwood and the
  crossroads. It showed the leaf piles and pits cut straight at their frame; fixed.
- Done: built-in Bink decoder, no ffmpeg (`engine/src/video/bink/`; reads its tables from the game's `binkw32.dll`).
- Done: CI on Linux, Windows and macOS, release workflow on `v*` tags (its publish step and the Windows / macOS binaries with game data are untried).
- Done: Options → Accessibility (colour-blind-safe colours, voice captions, sight key hold / toggle, reduced flashes).
- Done (2026-12-25): the AI upscaling run on Colab (x4plus): all characters, scenery, backdrops, interface and both cutscenes; sizes in `notes/rendering.md`. Left original: water splashes and the marks above heads. Checked in stills only, not yet by playing.
- Done: gamepad (SDL3, hot-plug; virtual cursor, clicks, camera, QuickActions, pause and speed, menus;
  Options → Game switch and cursor speed). Tested with synthetic SDL gamepad events only, not on a real pad yet;
  a profile name still needs the keyboard.
- Done: autosave (start, then every 3 min) and F6 rewind (2 minutes in 10 s steps).
- Done: language folder found like the launcher, `$RH_LANG` to choose (untested on a non-English copy).
- Done: game speed `[` / `]` and the Pause key (e058c75); pause-and-order was already there (Space).
