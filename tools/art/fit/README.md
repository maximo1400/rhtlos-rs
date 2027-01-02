# Local White Hart Fitting Generator

[`generate.py`](generate.py) generates the local fitting files required by
[`tools/art/white_hart/build.sh`](../white_hart/build.sh) directly from your own
copy of the original game data (`DATA/robinhood.{dic,bks}` and `DATA/Characters/*.rhs`)
and the tracked pose banks under `tools/art/`:

| Target | Output file (under `$RH_FIT_DIR`) | Inputs used |
|---|---|---|
| `marian` | `marian/shape.npz` | `LadyMarian.rhs`, `tools/art/robin/poses.npz` |
| `tuck` | `tuck/robe.npz` | `Friar Tuck.rhs`, `tools/art/tuck/poses.npz`, `tools/art/robin/poses.npz` |
| `guard_a` | `guard_a/poses.npz` | `Guard A00.rhs` (liveries A03/A05), `tools/art/{soldier_a,littlejohn,robin}/poses.npz` |
| `soldier_b` | `soldier_b/poses.npz` | `Soldier B00..B05.rhs`, `tools/art/{soldier_a,littlejohn,robin}/poses.npz` |
| `guard_b` | `guard_b/poses.npz` | `Guard B00.rhs` (liveries B03/B05), `tools/art/{soldier_a,littlejohn,robin}/poses.npz` |

All outputs and intermediate checkpoints stay strictly local under `$RH_FIT_DIR`
(default `${XDG_CACHE_HOME:-~/.cache}/robinhood-rs/remake`) and are never committed.

## Prerequisites

Python with CPU PyTorch, NumPy, SciPy and Pillow:

```sh
uv venv ~/.cache/robinhood-rs/remake/fit
uv pip install --python ~/.cache/robinhood-rs/remake/fit/bin/python \
  --extra-index-url https://download.pytorch.org/whl/cpu torch numpy scipy pillow
```

## Usage

Normally [`./play.sh`](../../../play.sh) invokes this automatically when fits are missing.
To run or check it directly:

```sh
# Validate existing fits without changing anything
~/.cache/robinhood-rs/remake/fit/bin/python tools/art/fit/generate.py --check --data /path/to/game

# Generate all four standard White Hart fits (resumable; skips already-valid outputs)
~/.cache/robinhood-rs/remake/fit/bin/python tools/art/fit/generate.py \
  --targets marian,tuck,guard_a,soldier_b --data /path/to/game --workers 4

# Generate a single target into a custom fit cache
~/.cache/robinhood-rs/remake/fit/bin/python tools/art/fit/generate.py \
  --targets marian --data /path/to/game --fit-dir /path/to/fit-cache
```

## Resumability

- Every target stores checkpoints under `<fit-dir>/.fit-work/<target>/`
  (`calib0.pt`, `calib.pt`, `shape.pt`, per-worker `res_w*.pt`, `axes.pt`).
- Final `.npz` files and checkpoints are written atomically via temporary sibling files.
- Re-running after an interruption skips completed frames/stages and already-valid `.npz` outputs.
- Pass `--force` to discard checkpoints and regenerate from scratch.
