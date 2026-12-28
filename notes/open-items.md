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
  the crossbowman (Astra), the pole-arm guards A and B, soldier B (two-handed sword) and the officers.
- Done (2026-12-27): Guisbourne, second version, 5216 frames (`tools/art/guisbourne`). The first looked too cartoonish in the game: flat
  colours, and poses that only matched in outline. Way of working for every figure now, all in `tools/art`: `paint.py` (folds, grime, dark
  creases; tones from the original's own pixels), `judge.py` (compares colours: ~0.33 good, 0.47 and more broken), `refit.py` (finds a pose
  again), `all.sh` (paints and packs), `side.py` (beside the original), `install.py`. The C++ helpers are built to `.so` next to them.
  Left to the original pictures: his animations 118-121, 127, 158-160, 178 and 179 (carried, curled up, bow and kneel).
- Done (2026-12-27): Robin in town clothes, 7584 frames (`tools/art/robintown`), installed. Known weak: carried poses 118, 120, 127, 128; the
  hooded archer's cloak (272-281) is packed but the engine never plays it (it belongs to the archery contest of H07).
- Done (2026-12-27): nine staff-fight poses of forest Robin found again (63_3, 65_3, 70_5, 72_5-7, 75_5, 75_11, 110_6; `tools/art/robin2/refit2.py`
  moves the whole body), installed. Still weak: 75_5 (head high), 96_1-3, carried 118, 120, 127, 128.
- Done (2026-12-27): the shield soldiers A00-A05, 33,984 frames (`tools/art/soldier_a`, `six.sh`), installed. Left to the original pictures:
  118-121, 127, 178, 179. Weak: the head in falls backwards (44, 49, 107, 110). All people together are 459 MB; loading time and memory
  did not change (H09, 12 s). Storing the six colours as one picture with six tables would save about 100 MB per soldier.
- Done (2026-12-27): the archer in six colours (`tools/art/archer`, `direct.py`), installed. Left to the original pictures: see its `drop.txt`.
  Weak: some falls (169, 206), the bow while climbing down (41).
- Done (2026-12-27): the crossbowman in six colours, 24,096 frames (`tools/art/crossbowman`), installed. Left to the original pictures: see its
  `drop.txt` (falls, lying, carried). Weak: some body turns in the close fight (68, 69, 70, 87, 93). `parts.py` compares colours by height.
- Done (2026-12-27): the hooded merry men with bow (3568 frames) and staff (3408), one figure (`tools/art/merryman_bow`, `merryman_staff`),
  installed. Left to the original pictures: 118-121, 127, 178, 179. Weak: some body turns in the close fight (68-70).
- Done (2026-12-27): the poor townsman, 1664 frames (`tools/art/man_poor`), installed. Left to the original pictures: 36-39, 49, 118-121,
  127, 158-160, 178, 179. Good test crowd: `H07_Not_MK@830,1190 --script`; `where.py RHS` lists where a figure stands.
- Done (2026-12-27): the old townsman, 1664 frames (`tools/art/man_old`), installed; same poses and same gaps as the poor one.
- Done (2026-12-28): Merry Man A's cap is one piece with a pointed brim (`hat.py`); Stuteley, Marian and Will got their original height back
  (`tools/art/heights.txt` lists each figure's `stretch.txt`; Guisbourne and Robin follow).
- Done (2026-12-28): Merry Men A (bow, sword, shield; 6256 frames), B (pitchfork; 5504) and C (club; 4912), installed
  (`tools/art/merryman_a`, `_b`, `_c`). Everyone standing in the Sherwood camp test view is now remade. Left to the original: rare movements 118-121,
  127, 134-136, 178, 179 and A's 128-132. A figure's `stretch.txt` (scale, drop) corrects its height without refitting; `extent.py` measures it.
- Open: crossbowman and archer are 2-5 pixels too short (same cure), the crossbowman's walk is too crouched. The captives by the
  pillory in `S01_Not_VL` are map pictures, still original, until they are freed.
- Done (2026-12-28): the three townswomen, about 1850 frames each (`tools/art/woman_poor`, `woman_friend`, `woman_rich`; poses by
  `fitwhole.py`, the gown rebuilt at every try), installed. Left to the original pictures: 118-121, 158-160, 178, 179.
  `tools/art/cover.py` lists what each figure leaves to the original.
- Done (2026-12-28): the friendly and the rich townsman (`tools/art/man_friend`, `man_rich`), installed; same gaps as the poor one.
- Done (2026-12-28), from playing: coins and purses at about a third of their loudness; fight music gives way after six
  seconds without a worse mood; camp jobs put a trade's own hero first, stop at 50 of an item and send the makers to train
  (with "Auto-assign camp jobs"); the team is restocked before the jobs are given out; the team of horses no longer blinks
  when it breaks loose; a movement a character pack covers only in part is drawn from the original throughout; scenery moves
  between its pictures (`render/motion.rs`): mills turn, animals glide, flags, smoke, water and leaves fade over.
  People still step at 25 pictures a second.
- Done (2026-12-27): Stuteley, 5425 frames (`tools/art/stuteley`), installed; with him every hero is remade. Left to the original pictures:
  118-121, 127, 178, 179, 255, 256. Weak: the free hand in some sword parries (104, 107).
- Done (2026-12-27): Lady Marian (`tools/art/marian`, `final.sh`), installed. Left to the original pictures: 120, 121, 127, 136, 179. Weak:
  118 (carried), 36 (over a ledge), the bow in falls (85, 110-117), 189 (hand short of the phial in four frames).
- Done (2026-12-27): Little John, 5664 frames (`tools/art/littlejohn`, `whole.sh`), installed; the closest match so far (0.31). Left to the
  original pictures: the leaf heap 136 and carried 120, 121, 179. Weak: the roll 127, the end of a ladder 36.
- Done (2026-12-27): Will Scarlet, 5984 frames (`tools/art/willscarlet`), installed. Left to the original pictures: movements 118-121,
  127, 135-137, 170, 172, 178, 179, 220, 255, 256. Weak: in some low fight poses the shield is turned too upright (79:3, 41:3, 27:7).
- Done (2026-12-27): Friar Tuck, 5056 frames (`tools/art/tuck`; run `tonefix.py` after any calibration), installed. Left to the original
  pictures: falls backwards 44, 49, 107, 110 and carried 118-121, 178, 179. Forest Robin's trailing foot in the run is corrected.
  The painter's outline was darker than the original's; its strength is now per figure in `rim.txt`, measured with `tools/art/rims.py`.
  Guisbourne is painted again with it.
- Done (2026-12-27): forest Robin, second version (`tools/art/robin2`, painted with the shared painter; run `tonefix.py` after calibration),
  installed. The first version's installed files are kept in the cache, `remake/robin/installed_v1`; `install.py` on it brings them back.
  Wrong poses still to correct: 65:3, 72:7, 75:5, 75:11, 110:6.
- Shape reference for every figure: `game/Manual.pdf` shows the original 3D figures at twice the sprites' size, heroes on PDF page 24,
  soldiers on page 36. `tools/art/arms.py` finds arms again (hands on hips), `tools/art/heads.py` shows heads large beside the original.
- Towns painted at twice the size: Derby, York, Lincoln, Leicester and Nottingham: all done.
  The 29 buildings that lie over them as sprites, closed or open, are painted, too (`engine/art/remade/closed`). Two small ones stay the
  original's or the HD pack's, York `Patch05` (63x93) and Lincoln `patch08` (25x65), as do doors, drawbridges, portcullises and winches.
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
