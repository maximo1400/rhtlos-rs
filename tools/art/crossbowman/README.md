# Crossbowman 00–05

One painted figure, six uniforms. Work folder: `~/.cache/robinhood-rs/remake/crossbowman2`, run in the engine's worktree.
`run2.sh` finds the heads again and paints every pose (and notes the material of every pixel), `finish.sh` packs, colours and checks.
`tint2.py` sets the tones by hand after `paint.py FOLDER calibrate`. `uniforms.py` learns the five other uniforms from the originals:
the same pixel in both banks tells how each material changes colour. `drop.txt`: movements left to the original pictures.
