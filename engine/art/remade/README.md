# Remade textures

New art, made for this engine in the original's composition, light and colours (Options → Game → *Remade textures*).

## Sherwood's crowns

`src/render/remade.rs` draws one picture per object in place of the original sprite, from `quilted/`.

| Object (Sherwood) | Bank frames | Size |
| --- | --- | --- |
| `Arbre01`, the tree-house oak's crown, top edge | 5554–5562 | 1344×682 |
| `Arbre02`, the row of crowns, top left | 5563–5571 | 1456×548 |
| `Arbre03`, the crown down the right edge | 5572–5580 | 928×980 |
| `Arbre04`, the round tree by the camp fire | 5581–5589 | 600×474 |
| `Arbre05`, the crown at the bottom edge | 5590–5598 | 736×462 |
| `Arbre06`, the wasps' nest tree by the stream | 5599–5607 | 560×400 |

`tools/art/quilt_crowns.py` made them, repeatable: small squares of the leaves painted for the crossroads (`ground/`), each
chosen for the light, colour and clumps the original crown has there, joined along quiet seams, in the original's outline.

Judge a new picture at zoom 1 with the whole scene in view, not only close up. Earlier ways are in the git history: freely
painted crowns turned to flat walls at zoom 1, and strokes laid from the original's colours looked rough on the new ground.

A picture is an 8-bit RGBA PNG, twice the size of the object's first frame, standing where that frame stands. It
holds the canopy only: the trunk is painted in the backdrop. The engine bends it for the nine sway frames.
The three big crowns also hide unfinished backdrop (sawn-off trunks, a floating bough, bare patches), so a new
picture must be dense wherever the original was, clear over the huts and bridges, and run right off the map's edge.
To try others without a build: `RH_REMADE_DIR=/folder/with/ArbreNN.png rhviewer ...`, or
`rhshots OUT Sherwood@770,800 --zoom 2 --remade`.

## Props of the crossroads

`props/FRAME.png`, by bank frame and twice its size, drawn by `src/render/remade/props.rs`: the bushes archers hide in
(at rest and the three frames in which they open), pits, leaf piles, nets under leaves, logs and rocks (at rest and set
off; while they roll or fall the original's frames are drawn). `tools/art/remake_props.py engine/art/remade/props` makes
all of them again: places, colours and outlines from the original, leaves, bark and stone from the pictures in
`ground/`. A hero hidden in a leaf
pile is a sprite of its own, tinted like the hero's clothes; those piles are here too. A player must find a pit or a hiding place as easily as before, so keep them as bright as the original.
Moss that hangs from a branch is painted strand by strand; rocks are painted boulders pulled into the outlines of the originals.
`tools/art/fire.py` makes the 20 frames of Sherwood's camp fire (5708 to 5727): flames alone, clear around, a loop.
The shadows of logs and rocks (`..._ombre`) need no picture: the engine darkens the new ground as much as they darken the old.

## Pickups and targets

`pickups/NAME.png`, drawn by `src/render/remade/pickups.rs`: all frames of what can be picked up, of the relics, and of the
targets for the bow. Enlarging their few pixels did not help, so each is a small solid model that
`tools/art/pickups.py engine/art/remade/pickups` renders at every angle (`march.py` is its renderer), standing where the
original stands. A sheet has the frames by bank frame, eight in a row, in cells of twice the largest frame's size and four
pixels; below them, in the same order, their shadows, black where the ground is dark. How dark is up to the engine
(fog, *Stronger shadows*). They must stay as bright and as easy to spot as the originals.

## Ground pictures

`ground/NAME.jpg` replaces the whole backdrop `NAME.map`, at twice its size (`src/render/remade/ground.rs`). Painted with
GPT Astra in overlapping tiles straight over the original, then warped back into place, its large-scale light taken from
the original, and joined along quiet seams. Everything must stay within a pixel or two: paths, masks and see-through
trees keep the original's outlines. The four pictures moved at most 1 px.
`Sherwood` keeps the original's unfinished places under the crowns, but for a smooth patch by the wasps' nest tree,
which shows beside the new crown and was filled with leaf litter.
`tools/art/camp.py patches` then laid leaf litter over the other places that had stayed smooth between the crowns (once: it
is in the picture).
`Sherwood-night` is the camp of the epilogue: `tools/art/camp.py night` puts the light of the original's night picture on the
new day, crowns and river included, and pastes in what only the night has (the music). Run it after a change to the camp's
ground, crowns or river. The engine gives the crowns that stand before the people this picture's colours; the original
draws the day's bright crowns and river over its night.
`tools/art/repaint_ground.py` cuts the tiles and puts the painted ones together (the prompt is in it).
It bends a painting only as a whole over some 80 pixels (`STIFF`): free to bend anywhere, it took a row of tiles or stones for the next
one, by up to 38 pixels, and roofs and walls came out wavy. Only the forest's pictures are still joined that way (`STIFF` 0). Where the painter moved
something it gives way a little more; 99 of 100 places of the towns now lie within a pixel of the map.

### Towns

After joining, the original's water was laid over the painting again, and its own picture where the painter had invented something. The west gable of
Nottingham's church is from a second painting of the front; there the painter had made the slope hollow.

The contest in Nottingham's castle (`Custom1`) has a stall, banners and targets besides: `Nottingham-custom1-*.jpg`, laid over the painting.
Cut on multiples of 8 pixels and saved as the painting is, they join it without a seam.

The painter's leaves were large and star-shaped in Leicester and Nottingham. `tools/art/quilt_trees.py` (trees outlined by hand in
`quilt_trees.txt`) makes others from the crossroads' leaves, and `town_leaves.py` lays their fine detail over the painting's own clumps and light.

`Derby.jpg` (3840×5504), `York.jpg` (6272×4636), `Lincoln.jpg` (5888×4352), `Leicester.jpg` (6272×3968) and `Nottingham.jpg` (4608×7040), JPEG quality 92 without colour subsampling. A town is painted only by day and ships only that:
the engine puts the light of the original's fog and night on it when the map loads (`src/render/remade/relight.rs`; `repaint_ground.py
light` is a rough preview). Walls in front of rooms, doors, drawbridges, candles and fires stay sprites: `src/render/remade/facing.rs` shows
the painting where they repeat the old ground, else the HD pack's or the original's frame in the original's light. Of moving water
and smoke it takes only what they change, so ice, water and what lies behind smoke are the painting's.
All pictures in `ground/` have a restart marker every 32 rows of blocks (Pillow: `restart_marker_rows=32`; without loss afterwards:
`jpegtran -copy all -optimize -restart 32`): between them several threads unpack the picture at once, else it takes four times as long.
To add a town: `ground/NAME.jpg` at exactly twice the map's size, a line in `TOWNS` (`ground.rs`) and a mission per light in `IN_TOWN`
of its tests, and in `SEEN` (`facing.rs`). Then look at every patch open and closed (`rhshots OUT MISSION@X,Y --remade --patch N`) and at the whole map in each light.

## Closed buildings

`closed/TOWN-NAME.jpg`: a sprite that hides a room (`Patch02`, `eglise`), or shows it open (York's `Patch01`, Lincoln's `Patch05`, `Patch09`), painted by GPT Astra over the original's day, at twice its size (rounded up to an
even number of the original's pixels). Fitted and toned as the tiles of the ground are (`register` with 40, `tone`), so tiles and edges run on in
the ground's painting; only the church's gable is as it came, because the ground has it so, too. In Leicester's
tower (`Patch04`) some stones are copied from further down: the painter's crop had a hatch there. Beyond the sprite's outline the picture is flat, to save room.
The engine cuts it out with the sprite and lights it (`src/render/remade/closed.rs`). To add one: the picture and a line in `CLOSED`, with the
sprite's place, size and bank frame by day (`rhshots --map` lists them).

## Running water

`water/` lets the streams of `Croisement03` and `Sherwood` run (`src/render/remade/water.rs`; the other two maps have none).
It is the ground's own painted water: `NAME.jpg` has it alone, with banks, stones and leaves filled in, `NAME.png` tells where
it shows, `NAME-flow.png` how fast it goes and where to. The engine lets three copies of it drift along the stream and take
turns, and lays the still ground back over them, so stones, logs and banks stay as painted.

`tools/art/make_water.py` makes all of it again from the ground pictures and the original's river sprites: run it after a
change to either ground. A stone or branch that drifts along with the water goes into its list `still`
(`--debug DIR` draws the stream over the ground).

The white rims round the stones of `Croisement03` were toned down once in the ground picture itself
(`make_water.py --calm Croisement03`).

## Interface

`src/ui/paint.rs` (`REMADE`) draws these at twice the size of the pictures of `DEFAULT.RES` they stand for.

- `astra/scroll.png`, 992×2000, for the scrolls `PIC 0xa2` and `0x93`: painted with GPT Astra. The last 96 rows are the
  lower roll; what is above can be cut at any height, so a message of any length gets a scroll that is not stretched.
- `astra/map.png`, 1258×960, for the campaign map `PIC 0x7b`: painted with GPT Astra, every place where it was, since
  markers and buttons lie over it. Towns with a mission light up in this map's own drawing.

- The paper of both has the grain of the original it stands for (combed fibres, leathery dents), three quarters as
  strong, laid on by `tools/art/paper_grain.py`; the map's towns and trees keep their own surface.
- `faces/ID.jpg` and `ID.png`: the speakers' portraits (`src/ui/faces.rs`), cut out of their square of paper by
  `tools/art/cut_faces.py` from the upscaled originals of `rhhdpack --interface`.

- `ui/`: hero cards, action icons, HUD buttons and leaves, seals, cursors, signs over heads and menu pieces, every state
  and frame (`src/ui/icons.rs`). `tools/art/make_ui.py HD_FOLDER engine/art/remade/ui [GROUP...]` makes them from the
  upscaled originals: grain filtered out, brightness taken back from the original, a smooth outline instead of the key
  colour's steps. The wax seals are drawn anew as a relief (`tools/art/seals.py`).
  `scenes`, `figures` and `heads` are the pictures in message scrolls (group `messages`, from the game's `Level.res`);
  figures and heads are cut out of their sand and paper. `map` (`tools/art/campaign.py`): shields and crossroads' arrows
  drawn anew, and the armies' men, taken off the old map by comparing it with their picture, on new arrows; `films`: the
  stills of the two films; `marks`: splashes and the ghost of a QuickAction. A group is a sheet of colours (`.jpg`),
  one of opacity (`.png`) and a list (`.txt`: id, slot, place, original size); a picture not listed stays the original.

`fonts/`: the lettering (`src/text/lettering.rs`) is drawn from two typefaces under the SIL Open Font License (texts
beside them): New Rocker by Pablo Impallari, Brenda Gallo and Rodrigo Fuenzalida for all text, Pirata One by Rodrigo Fuenzalida and Nicolas Massi for
titles. Size, average width and colours are measured from the game's own bitmap fonts when it starts.

Look at them: `rhui --remade --out-dir DIR` (menus, HUD, map), `rhtext MISSION --show-text 0 --remade --out FILE`.
