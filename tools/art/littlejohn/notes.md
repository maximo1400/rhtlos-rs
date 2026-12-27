# Notes for the shared painter (people/paint.py), from Little John
- Hair, beard and fringe only a few pixels wide: calibration mixes skin and cape into them and the hair came out blond. `hairtones.py` puts colors.py's tones back. The painter's guard works only for hair darker than 40.
- No kind for wood: the staff runs as `blade`, which keeps the ramp of colors.py.
- No kind for leaves (fine speckle): the cloak runs as `leather`; the original is more speckled.
- The painter has no dark edge outside the body, so a figure measured on the original must be made as wide as the original with its edge (PLUMP in model.py: +0.38 a side).
- people/refit.py ties a staff to the trunk, and curled poses (127) or kneeling ones (110:3-4) scored better while being nonsense: look before merging.
