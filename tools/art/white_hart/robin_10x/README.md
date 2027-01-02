# White Hart Robin · 10× sculpt study

Run `bash tools/art/white_hart/robin_10x/compare.sh` from the repository root.
Set `PYTHON` to an art environment with NumPy, SciPy and Pillow if the local
default is unavailable. The script also uses g++, Liberation Sans Bold and
the fitted Robin 2 poses. It compiles the rasterizer and loads private copies
of the rig and painter in a temporary directory. No pack is built or installed.

The standing pose `134_0` is the sole test case. Both rows use the White Hart
palette, lighting, rig, stretch and rim settings. The files in `review/folklore`
are regenerated on each run.

- `robin-10x-game.png` pairs 1× and 2× views in four directions, downsampled
  with Lanczos from the 4× painter output before RGB565 packing. These are
  sprite previews. The engine's texture filter and scenery can affect contrast.
- `robin-10x-detail.png` uses the game camera at 14 samples per bank pixel.
- `robin-10x-study.png` uses 24 samples per bank pixel. The head views lower
  the camera by rotating the figure 25 degrees. The hand uses the game camera.

The experimental mesh has 442,316 triangles versus 44,152 (10.02×).
Counts split every quad into two triangles as the painter does. The mesh
arrays hold 224,966 versus 23,486 vertex records, including unreferenced
vertices left from replaced rig parts. Additional geometry shapes the face,
curled fingers, swept hair, turned brim, feather barbs, pleated cape, garment
folds, clasp, bracers, boots, fletching and staff bindings.

The script times mesh construction once and then the 16-direction 4× pass,
including triangulation, normals, rasterization, shading and RGBA conversion.
Timing excludes setup, PNG encoding, higher-resolution views and packing.
The game consumes baked sprites, so timings describe offline work. Animation
coverage, full pack size, runtime memory and frame time were not measured.

One local run with single-threaded BLAS measured 0.177 s to construct the
approved mesh and 0.497 s to paint it. The experiment took 1.462 s and
1.054 s respectively, or 2.516 s total versus 0.674 s (3.73×). These are
single-pose wall times and will vary with machine load.
