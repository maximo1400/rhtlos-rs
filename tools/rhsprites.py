#!/usr/bin/env python3
"""Robin Hood: The Legend of Sherwood sprite bank reader (Data/RobinHood.dic + Data/RobinHood.bks).

Format, from RHframeholder.cpp loader (Game.exe FUN_00504040 / FUN_005069d0) and verified against the files:

robinhood.dic (index, little-endian)
    u32  magic 0x0003EBC9
    u16  palette_count
    palette_count x:
        u16  entry_count
        entry_count x 4 x u16 RGB565   (one entry = colors for 4 horizontal pixels;
                                         loader rewrites 0x07E0 -> 0x07C0, the transparent key)
    u32  frame_count
    frame_count x 14-byte record:
        u16 width, u16 height, u32 bks_offset, u32 byte_size, u16 palette (0xFFFF = not paletted)

robinhood.bks (pixel data, no header)
    Paletted frame: height rows of ceil(width/4) u16 indices; index i -> palette entry i (4 pixels).
    Unpaletted frames (palette 0xFFFF, 10,134): row-span RGB565 (decoded by rhsprites_raw.py; see notes/rawsprites.md).

Usage:
    rhsprites.py info
    rhsprites.py png FRAME_ID [FRAME_ID...] -o OUTDIR
"""
import argparse
import mmap
import os
import struct
import sys
import zlib
from pathlib import Path

TRANSPARENT = {0x07C0, 0x07E0}
KEY_TRANSPARENT = 0x07C0
KEY_TRANSPARENT_ALT = 0x07E0
# 0x001F (pure blue): confirmed shadow key (background darkened to 153/256 in FUN_005ec5f0; see notes/rendering.md),
# drawn here as translucent black.
SHADOW = 0x001F
SHADOW_RGBA = bytes((0, 0, 0, 110))


def resolve_data_dir(game_dir: Path | str | None = None) -> Path:
    root = Path(game_dir) if game_dir else Path(os.environ["RH_GAME_DIR"]) if os.environ.get("RH_GAME_DIR") else Path(__file__).resolve().parent.parent / "game"
    if (root / "robinhood.dic").is_file():
        return root
    if root.is_dir():
        for name in ("DATA", "Data", "data"):
            cand = root / name
            if cand.is_dir():
                return cand
        for child in root.iterdir():
            if child.is_dir() and child.name.lower() == "data":
                return child
    return root / "DATA"


DATA_DIR = resolve_data_dir()


class SpriteBank:
    def __init__(self, data_dir: Path = DATA_DIR):
        dic = (data_dir / "robinhood.dic").read_bytes()
        magic, npal = struct.unpack_from("<IH", dic, 0)
        if magic != 0x0003EBC9:
            raise ValueError(f"bad .dic magic {magic:#x}")
        off = 6
        self.palettes = []
        for _ in range(npal):
            (count,) = struct.unpack_from("<H", dic, off)
            off += 2
            self.palettes.append(struct.unpack_from(f"<{count * 4}H", dic, off))
            off += count * 8
        (nframes,) = struct.unpack_from("<I", dic, off)
        off += 4
        self.frames = [struct.unpack_from("<HHIIH", dic, off + 14 * i) for i in range(nframes)]
        if off + 14 * nframes != len(dic):
            raise ValueError("index size mismatch")
        with open(data_dir / "robinhood.bks", "rb") as f:
            self.bks = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)

    def decode(self, frame_id: int):
        """Return (width, height, rgba bytes) or None if the frame is not paletted."""
        w, h, off, _size, pal = self.frames[frame_id]
        if pal == 0xFFFF:
            return None
        palette = self.palettes[pal]
        stride = (w + 3) // 4
        idx = struct.unpack_from(f"<{stride * h}H", self.bks, off)
        out = bytearray(w * h * 4)
        for y in range(h):
            row = idx[y * stride : (y + 1) * stride]
            for sx, i in enumerate(row):
                for k in range(4):
                    x = sx * 4 + k
                    if x >= w:
                        break
                    c = palette[i * 4 + k]
                    if c in TRANSPARENT:
                        continue
                    p = (y * w + x) * 4
                    if c == SHADOW:
                        out[p : p + 4] = SHADOW_RGBA
                        continue
                    r, g, b = (c >> 11) & 31, (c >> 5) & 63, c & 31
                    out[p : p + 4] = bytes(((r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2), 255))
        return w, h, bytes(out)

    def decode_565(self, frame_id: int):
        """Return (width, height, raw little-endian u16 RGB565 bytes) with 0x07E0 normalized to 0x07C0.

        Matches engine/src/formats/bank.rs::SpriteBank::decode_565 for paletted frames; returns None if raw.
        """
        w, h, off, _size, pal = self.frames[frame_id]
        if pal == 0xFFFF:
            return None
        palette = self.palettes[pal]
        stride = (w + 3) // 4
        idx = struct.unpack_from(f"<{stride * h}H", self.bks, off)
        norm = getattr(self, "_pal565", None)
        if norm is None:
            norm = {}
            self._pal565 = norm
        pal_norm = norm.get(pal)
        if pal_norm is None:
            pal_norm = tuple(KEY_TRANSPARENT if c == KEY_TRANSPARENT_ALT else c for c in palette)
            norm[pal] = pal_norm
        px = []
        full = w // 4
        tail = w % 4
        for y in range(h):
            base = y * stride
            for sx in range(full):
                p = idx[base + sx] * 4
                px.extend(pal_norm[p : p + 4])
            if tail:
                p = idx[base + full] * 4
                px.extend(pal_norm[p : p + tail])
        return w, h, struct.pack(f"<{w * h}H", *px)

    def source_crc(self, frame_id: int) -> int:
        """CRC-32 over (u32 w, u32 h, u16 pixels), matching engine/src/hdcharacters.rs::source_crc."""
        dec = self.decode_565(frame_id)
        if dec is None:
            raise ValueError(f"frame {frame_id} is not paletted")
        w, h, raw = dec
        crc = zlib.crc32(struct.pack("<II", w, h))
        return zlib.crc32(raw, crc) & 0xFFFFFFFF


def read_rhs(path: Path):
    """Parse a .rhs animation file -> list of objects.

    u32 magic 0x0003EBC9, u16 object_count, then per object:
        char name[32]; u16 group_count; u16 max_w; u16 max_h; u32 anchor_x; u32 anchor_y
        group_count x { u16 frame_count; u16 unk (0 <= unk < frame_count; often frame_count-1);
                        u32 point_x; u32 point_y; u16 anim_id;
                        frame_count x { u32 bank_frame; u16 duration; i16 extra (-10..15, pixels moved at frame start; abs value used);
                                        u16 x; u16 y; u16 flags } }
    Frame x,y = top-left of the bank frame on the object's canvas (anchor (150,150) or (0,0)).
    """
    b = path.read_bytes()
    magic, nobj = struct.unpack_from("<IH", b, 0)
    if magic != 0x0003EBC9:
        raise ValueError(f"{path}: bad magic {magic:#x}")
    off, objs = 6, []
    for _ in range(nobj):
        name = b[off : off + 32].split(b"\0")[0].decode("latin-1")
        ng, mw, mh, ax, ay = struct.unpack_from("<HHHII", b, off + 32)
        off += 46
        groups = []
        for _ in range(ng):
            nf, unk, px, py, gflags = struct.unpack_from("<HHIIH", b, off)
            off += 14
            # (bank_frame, duration, x, y, flags, extra) -- extra is the i16 after the u16 duration
            frames = []
            for i in range(nf):
                fid, dur, extra, fx, fy, ffl = struct.unpack_from("<IHhHHH", b, off + 14 * i)
                frames.append((fid, dur, fx, fy, ffl, extra))
            off += 14 * nf
            groups.append({"unk": unk, "point": (px, py), "flags": gflags, "frames": frames})
        objs.append({"name": name, "max_size": (mw, mh), "anchor": (ax, ay), "groups": groups})
    if off != len(b):
        raise ValueError(f"{path}: {len(b) - off} trailing bytes")
    return objs


def contact_sheet(bank: SpriteBank, obj, groups, max_frames=12, scale=2):
    """Rows = groups, columns = frames, each cell the union bbox of placed frames. Returns (w, h, rgba)."""
    cells, x0, y0, x1, y1 = [], 10**9, 10**9, -1, -1
    for gi in groups:
        row = []
        for fid, _dur, fx, fy, _fl, _extra in obj["groups"][gi]["frames"][:max_frames]:
            res = bank.decode(fid)
            if res:
                w, h, px = res
                x0, y0, x1, y1 = min(x0, fx), min(y0, fy), max(x1, fx + w), max(y1, fy + h)
                row.append((fx, fy, w, h, px))
        cells.append(row)
    if x1 < 0:
        return None
    cw, ch = (x1 - x0) * scale, (y1 - y0) * scale
    ncol = max(len(r) for r in cells)
    W, H = ncol * cw, len(cells) * ch
    out = bytearray(W * H * 4)
    for ri, row in enumerate(cells):
        for ci, (fx, fy, w, h, px) in enumerate(row):
            ox, oy = ci * cw + (fx - x0) * scale, ri * ch + (fy - y0) * scale
            for y in range(h):
                for x in range(w):
                    p = px[(y * w + x) * 4 : (y * w + x) * 4 + 4]
                    if p[3]:
                        for dy in range(scale):
                            q = ((oy + y * scale + dy) * W + ox + x * scale) * 4
                            out[q : q + 4 * scale] = p * scale
    # light grid background for readability
    for i in range(0, len(out), 4):
        if out[i + 3] == 0:
            gx, gy = (i // 4) % W // cw, (i // 4) // W // ch
            v = 235 if (gx + gy) % 2 else 215
            out[i : i + 4] = bytes((v, v, v, 255))
    return W, H, bytes(out)


def write_png_rgba(path: Path, w: int, h: int, rgba: bytes):
    def chunk(tag, body):
        return struct.pack(">I", len(body)) + tag + body + struct.pack(">I", zlib.crc32(tag + body))

    rows = b"".join(b"\x00" + rgba[y * w * 4 : (y + 1) * w * 4] for y in range(h))
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(rows, 6))
        + chunk(b"IEND", b"")
    )


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("info")
    p = sub.add_parser("png")
    p.add_argument("frames", nargs="+", type=lambda s: int(s, 0))
    p.add_argument("-o", "--out", type=Path, default=Path("."))
    p = sub.add_parser("rhs", help="list objects/groups in a .rhs file")
    p.add_argument("file", type=Path)
    p = sub.add_parser("sheet", help="render a contact sheet: rows=groups, cols=frames")
    p.add_argument("file", type=Path)
    p.add_argument("--object", type=int, default=0)
    p.add_argument("--groups", default="0:16", help="python slice, e.g. 0:16 or 0:736:16")
    p.add_argument("--frames", type=int, default=12)
    p.add_argument("--scale", type=int, default=2)
    p.add_argument("-o", "--out", type=Path, required=True)
    a = ap.parse_args()
    if a.cmd == "rhs":
        for i, o in enumerate(read_rhs(a.file)):
            print(f"[{i}] {o['name']!r} groups={len(o['groups'])} max={o['max_size']} anchor={o['anchor']}")
            for gi, g in enumerate(o["groups"]):
                durs = [f[1] for f in g["frames"]]
                print(f"   g{gi}: {len(g['frames'])} frames unk={g['unk']} point={g['point']} flags={g['flags']:#x} "
                      f"first={g['frames'][0][0] if g['frames'] else None} durations={durs}")
        return
    bank = SpriteBank()
    if a.cmd == "sheet":
        obj = read_rhs(a.file)[a.object]
        sl = slice(*[int(x) if x else None for x in a.groups.split(":")])
        res = contact_sheet(bank, obj, range(len(obj["groups"]))[sl], a.frames, a.scale)
        if res is None:
            sys.exit("no paletted frames in selection")
        write_png_rgba(a.out, *res)
        print(f"{obj['name']}: {res[0]}x{res[1]} -> {a.out}")
        return
    if a.cmd == "info":
        n_unpal = sum(1 for f in bank.frames if f[4] == 0xFFFF)
        print(f"palettes: {len(bank.palettes)}  frames: {len(bank.frames)}  unpaletted: {n_unpal}")
        return
    a.out.mkdir(parents=True, exist_ok=True)
    for fid in a.frames:
        res = bank.decode(fid)
        if res is None:
            print(f"frame {fid}: unpaletted, skipped", file=sys.stderr)
            continue
        w, h, rgba = res
        path = a.out / f"frame_{fid:06d}.png"
        write_png_rgba(path, w, h, rgba)
        print(f"frame {fid}: {w}x{h} -> {path}")


if __name__ == "__main__":
    main()
