#!/usr/bin/env python3
"""Automated local fitting generator for White Hart character assets.

Generates the local fitting files required by `tools/art/white_hart/build.sh` from the
player's own game data and tracked repository pose banks (never copying pre-cached fits):
  - `marian/shape.npz`    (Lady Marian gown/bodice dimensions)
  - `tuck/robe.npz`       (Friar Tuck habit volumes)
  - `guard_a/poses.npz`   (North Star spearman pose bank + halberd blade axis)
  - `soldier_b/poses.npz` (North Star knight pose bank + sword/visor extras)
  - `guard_b/poses.npz`   (North Star lancer pose bank, when requested)

All intermediate checkpoints are stored under `<fit-dir>/.fit-work/<target>` so runs
resume cleanly after interruption and skip already-valid fits on repeat runs.
"""
from __future__ import annotations

import argparse
import os
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from common import (  # noqa: E402
    FIT_FILES,
    default_fit_dir,
    fit_output_path,
    open_bank_and_groups,
    parse_anim_filter,
    read_drop_set,
    validate_fit,
)

DEFAULT_TARGETS = ("marian", "tuck", "guard_a", "soldier_b")
ALL_TARGETS = ("marian", "tuck", "guard_a", "soldier_b", "guard_b")
RHS_FOR_TARGET = {
    "guard_a": "Guard A00.rhs",
    "soldier_b": "Soldier B00.rhs",
    "guard_b": "Guard B00.rhs",
}


def expected_anims_for(target: str, game_dir: Path | None, anims: list[int] | None) -> set[int] | None:
    if target not in RHS_FOR_TARGET:
        return None
    if anims is not None:
        return set(anims)
    try:
        _, byid, _ = open_bank_and_groups(RHS_FOR_TARGET[target], game_dir)
    except Exception:
        return None
    drop = read_drop_set(target)
    return {a for a in byid if a not in drop}


def main() -> int:
    ap = argparse.ArgumentParser(description="Generate local White Hart fitting files from game data.")
    ap.add_argument(
        "--targets",
        default=",".join(DEFAULT_TARGETS),
        help=f"Comma-separated targets from {','.join(ALL_TARGETS)} (default: {','.join(DEFAULT_TARGETS)})",
    )
    ap.add_argument("--data", type=Path, default=None, help="Game directory containing DATA/ (default: $RH_GAME_DIR or ./game)")
    ap.add_argument("--fit-dir", type=Path, default=None, help="Output fit directory (default: $RH_FIT_DIR or ~/.cache/robinhood-rs/remake)")
    ap.add_argument("--workers", type=int, default=max(1, min(4, (os.cpu_count() or 2) // 2)), help="Parallel workers for pose-bank fitting")
    ap.add_argument("--threads", type=int, default=2, help="PyTorch CPU threads for single-process stages")
    ap.add_argument("--steps", type=int, default=None, help="Override calibration Adam steps (default: 800 marian, 700 tuck/guards/knight)")
    ap.add_argument("--anims", default=None, help="Optional comma-separated animation IDs for pose-bank targets (smoke tests)")
    ap.add_argument("--force", action="store_true", help="Ignore existing fits/checkpoints and regenerate from scratch")
    ap.add_argument("--check", action="store_true", help="Only validate existing fits; exit 0 if all valid, 1 if any missing/invalid")
    ap.add_argument("--_worker", choices=("guard_a", "guard_b", "soldier_b"), default=None, help=argparse.SUPPRESS)
    ap.add_argument("--_part", default=None, help=argparse.SUPPRESS)
    args = ap.parse_args()

    fit_dir = (args.fit_dir or default_fit_dir()).expanduser().resolve()
    game_dir = args.data.expanduser().resolve() if args.data else None
    if game_dir is not None:
        os.environ["RH_GAME_DIR"] = str(game_dir)
    anims = parse_anim_filter(args.anims)

    if args._worker:
        if args._worker in ("guard_a", "guard_b"):
            from guard_poses import GuardFitter

            fitter = GuardFitter(args._worker, fit_dir, game_dir=game_dir, threads=args.threads, load_shape=True)
            fitter.solve_part(args._part or "w0", anims or [])
            return 0
        if args._worker == "soldier_b":
            from soldier_b_poses import SoldierBFitter

            fitter = SoldierBFitter(fit_dir, game_dir=game_dir, threads=args.threads, load_shape=True)
            fitter.solve_part(args._part or "w0", anims or [])
            return 0

    targets = [t.strip() for t in args.targets.split(",") if t.strip()]
    unknown = [t for t in targets if t not in FIT_FILES]
    if unknown:
        print(f"error: unknown fit target(s): {', '.join(unknown)} (expected: {', '.join(ALL_TARGETS)})", file=sys.stderr)
        return 2

    if args.check:
        all_ok = True
        for t in targets:
            p = fit_output_path(fit_dir, t)
            ok, detail = validate_fit(t, p, expected_anims=expected_anims_for(t, game_dir, anims))
            status = "OK" if ok else "MISSING"
            print(f"{status:7s} {t:10s} {p} ({detail})")
            all_ok = all_ok and ok
        return 0 if all_ok else 1

    # Verify torch is available before starting any generation.
    need_gen = []
    for t in targets:
        p = fit_output_path(fit_dir, t)
        if args.force:
            need_gen.append(t)
        else:
            ok, detail = validate_fit(t, p, expected_anims=expected_anims_for(t, game_dir, anims))
            if ok:
                print(f"[fit] {t}: reusing {p} ({detail})", flush=True)
            else:
                need_gen.append(t)

    if not need_gen:
        return 0

    try:
        import torch  # noqa: F401
        import scipy  # noqa: F401
    except ImportError as exc:
        print(
            f"error: missing Python dependency for local fitting ({exc}).\n"
            "Install PyTorch + NumPy + SciPy + Pillow in a local venv, e.g.:\n"
            "  uv venv ~/.cache/robinhood-rs/remake/fit && "
            "uv pip install --python ~/.cache/robinhood-rs/remake/fit/bin/python "
            "--index-url https://download.pytorch.org/whl/cpu torch numpy scipy pillow",
            file=sys.stderr,
        )
        return 1

    for t in need_gen:
        if t == "marian":
            from marian_shape import generate_marian_shape

            generate_marian_shape(fit_dir, game_dir=game_dir, steps=args.steps if args.steps is not None else 800, threads=args.threads, force=args.force)
        elif t == "tuck":
            from tuck_robe import generate_tuck_robe

            generate_tuck_robe(fit_dir, game_dir=game_dir, steps=args.steps if args.steps is not None else 700, threads=args.threads, force=args.force)
        elif t in ("guard_a", "guard_b"):
            from guard_poses import generate_guard_poses

            generate_guard_poses(
                t,
                fit_dir,
                game_dir=game_dir,
                steps=args.steps if args.steps is not None else 700,
                workers=args.workers,
                threads=args.threads,
                anims=anims,
                force=args.force,
            )
        elif t == "soldier_b":
            from soldier_b_poses import generate_soldier_b_poses

            generate_soldier_b_poses(
                fit_dir,
                game_dir=game_dir,
                steps=args.steps if args.steps is not None else 700,
                workers=args.workers,
                threads=args.threads,
                anims=anims,
                force=args.force,
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
