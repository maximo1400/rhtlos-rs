"""Shared helpers for automated local White Hart character fitting.

All generated fits and intermediate checkpoints stay strictly local under
`RH_FIT_DIR` (default: `${XDG_CACHE_HOME:-~/.cache}/robinhood-rs/remake`).
"""
from __future__ import annotations

import os
import sys
from pathlib import Path
from typing import Any

import numpy as np

REPO_ROOT = Path(__file__).resolve().parents[3]
TOOLS_DIR = REPO_ROOT / "tools"
ART_DIR = TOOLS_DIR / "art"

if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from rhsprites import SpriteBank, read_rhs, resolve_data_dir  # noqa: E402

FIT_FILES = {
    "marian": "marian/shape.npz",
    "tuck": "tuck/robe.npz",
    "guard_a": "guard_a/poses.npz",
    "soldier_b": "soldier_b/poses.npz",
    "guard_b": "guard_b/poses.npz",
}

CORE_JOINTS = (
    "pelvis",
    "chest",
    "neck",
    "head",
    "hdf",
    "hdu",
    "shL",
    "elL",
    "wrL",
    "haL",
    "hiL",
    "knL",
    "anL",
    "toL",
    "shR",
    "elR",
    "wrR",
    "haR",
    "hiR",
    "knR",
    "anR",
    "toR",
)


def default_cache_dir() -> Path:
    if os.environ.get("XDG_CACHE_HOME"):
        return Path(os.environ["XDG_CACHE_HOME"]) / "robinhood-rs"
    if sys.platform == "darwin":
        return Path.home() / "Library" / "Caches" / "robinhood-rs"
    if sys.platform == "win32":
        base = os.environ.get("LOCALAPPDATA") or os.environ.get("APPDATA")
        return (Path(base) if base else Path.home()) / "robinhood-rs" / "cache"
    return Path.home() / ".cache" / "robinhood-rs"


def default_fit_dir() -> Path:
    if os.environ.get("RH_FIT_DIR"):
        return Path(os.environ["RH_FIT_DIR"])
    return default_cache_dir() / "remake"


def fit_output_path(fit_dir: Path, target: str) -> Path:
    return fit_dir / FIT_FILES[target]


def fit_work_dir(fit_dir: Path, target: str) -> Path:
    return fit_dir / ".fit-work" / target


def load_pt(path: Path) -> Any:
    import torch

    try:
        return torch.load(path, map_location="cpu", weights_only=False)
    except TypeError:
        return torch.load(path, map_location="cpu")


def save_pt_atomic(path: Path, obj: Any) -> None:
    import torch

    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f".{path.name}.{os.getpid()}.tmp")
    torch.save(obj, tmp)
    os.replace(tmp, path)


def save_npz_atomic(path: Path, **arrays: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f".{path.stem}.{os.getpid()}.tmp.npz")
    np.savez(tmp, **arrays)
    os.replace(tmp, path)


def open_bank_and_groups(rhs_name: str, game_dir: Path | None = None):
    data_dir = resolve_data_dir(game_dir)
    bank = SpriteBank(data_dir)
    chars_dir = data_dir / "Characters"
    rhs_path = chars_dir / rhs_name
    if not rhs_path.is_file():
        # Case-insensitive fallback for Linux filesystems with mixed-case extracts.
        want = rhs_name.lower()
        for cand in chars_dir.iterdir():
            if cand.name.lower() == want:
                rhs_path = cand
                break
    obj = read_rhs(rhs_path)[0]
    byid: dict[int, list[dict]] = {}
    for g in obj["groups"]:
        byid.setdefault(g["flags"], []).append(g)
    return bank, byid, data_dir


def decode_cell(bank: SpriteBank, frame, x0: int, y0: int, w: int, h: int) -> np.ndarray:
    res = bank.decode(frame[0])
    canvas = np.zeros((h, w, 4), np.uint8)
    if res is None:
        return canvas
    fw, fh, px = res
    arr = np.frombuffer(px, np.uint8).reshape(fh, fw, 4)
    ox, oy = frame[2] - x0, frame[3] - y0
    y1, x1 = max(oy, 0), max(ox, 0)
    sub = arr[y1 - oy : h - oy, x1 - ox : w - ox]
    canvas[y1 : y1 + sub.shape[0], x1 : x1 + sub.shape[1]] = sub
    return canvas


def read_drop_set(art_subdir: str) -> set[int]:
    p = ART_DIR / art_subdir / "drop.txt"
    if not p.is_file():
        return set()
    return {int(tok.strip()) for tok in p.read_text().split(",") if tok.strip()}


def parse_anim_filter(spec: str | None) -> list[int] | None:
    if not spec:
        return None
    out: list[int] = []
    for tok in spec.split(","):
        tok = tok.strip()
        if not tok:
            continue
        out.append(int(tok))
    return out


def validate_fit(
    target: str,
    path: Path,
    *,
    expected_anims: set[int] | None = None,
) -> tuple[bool, str]:
    """Validate that a local fit file exists and has the required schema and finite values."""
    if not path.is_file():
        return False, "missing"
    try:
        z = np.load(path)
    except Exception as exc:
        return False, f"unreadable npz: {exc}"
    try:
        if target == "marian":
            required = {"rw": (8,), "rd": (8,), "hem": (), "tw": (5,), "td": (5,), "ty": (5,)}
            for key, shape in required.items():
                if key not in z.files:
                    return False, f"missing key {key}"
                arr = np.asarray(z[key])
                if arr.shape != shape:
                    return False, f"{key} shape {arr.shape} != {shape}"
                if not np.isfinite(arr).all():
                    return False, f"{key} has non-finite values"
            return True, "valid (6 shape arrays)"

        if target == "tuck":
            if "balls" not in z.files:
                return False, "missing key balls"
            arr = np.asarray(z["balls"])
            if arr.ndim != 2 or arr.shape[1] != 5 or arr.shape[0] < 10:
                return False, f"unexpected balls shape {arr.shape}"
            if not np.isfinite(arr).all():
                return False, "balls has non-finite values"
            return True, f"valid ({arr.shape[0]} robe volumes)"

        if target in ("guard_a", "soldier_b", "guard_b"):
            for key in ("names", "cam"):
                if key not in z.files:
                    return False, f"missing key {key}"
            names = [str(v) for v in z["names"]]
            need = set(CORE_JOINTS) | {"bow0", "bow1", "bow2"}
            if target == "guard_a":
                need.add("axe")
            elif target == "soldier_b":
                need |= {"face", "be", "swP", "swT", "swF"}
            missing_names = sorted(need - set(names))
            if missing_names:
                return False, f"missing joint names {missing_names[:5]}"
            pose_keys = [k for k in z.files if "_" in k and k[0].isdigit()]
            if not pose_keys:
                return False, "contains 0 poses"
            present_anims = {int(k.split("_")[0]) for k in pose_keys}
            if expected_anims is not None:
                missing_anims = sorted(expected_anims - present_anims)
                if missing_anims:
                    return False, f"incomplete ({len(present_anims)}/{len(expected_anims)} anims; missing {missing_anims[:6]})"
            # Spot-check pose shape & finiteness on first and last poses
            for k in (pose_keys[0], pose_keys[-1]):
                arr = np.asarray(z[k])
                if arr.shape != (len(names), 3):
                    return False, f"pose {k} shape {arr.shape} != ({len(names)}, 3)"
                if not np.isfinite(arr).all():
                    return False, f"pose {k} has non-finite values"
            return True, f"valid ({len(pose_keys)} poses across {len(present_anims)} anims)"

        return False, f"unknown target {target}"
    finally:
        z.close()
