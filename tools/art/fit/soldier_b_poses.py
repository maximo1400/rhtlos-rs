"""Generate local pose bank `soldier_b/poses.npz` (North Star two-handed knight).

Automates the full local fitting pipeline from the original `Soldier B00..B05.rhs` sprites +
tracked repo pose banks (`tools/art/{soldier_a,littlejohn,robin}/poses.npz`):
  0. Decode distinct Soldier B sprites across all 6 liveries into `work/all/*.npy` (resumable)
  1. Calibrate body proportions and colours (`calib0.pt` -> `calib.pt` -> `shape.pt`)
  2. Solve every non-dropped distinct animation frame (`res_w*.pt`, parallel & resumable)
  3. Smooth cycles, pin standing feet & two-hand sword grip, append extras -> atomic `poses.npz`
"""
from __future__ import annotations

import os
import subprocess
import sys
import time
from pathlib import Path

import numpy as np
import torch
from numpy.lib.format import open_memmap
from scipy.ndimage import binary_dilation, binary_opening, distance_transform_edt as edt

from common import (
    ART_DIR,
    decode_cell,
    fit_output_path,
    fit_work_dir,
    load_pt,
    open_bank_and_groups,
    read_drop_set,
    save_npz_atomic,
    save_pt_atomic,
    validate_fit,
)

N = (
    ["pelvis", "chest", "neck", "head", "hdf", "hdu"]
    + [j + s for s in "LR" for j in ("sh", "el", "wr", "ha", "hi", "kn", "an", "to")]
    + ["bow0", "bow1", "bow2"]
)
I = {n: i for i, n in enumerate(N)}
GW, OX, OY = 190, 95, 125
NS, KN = 64, 16
SL = dict(
    root=slice(0, 3),
    pel=slice(3, 9),
    che=slice(9, 15),
    hea=slice(15, 21),
    limb=slice(21, 57),
    sp=slice(57, 58),
    hof=slice(58, 61),
    sm=slice(61, 64),
    su=slice(64, 67),
)
NP = 67
LOOSE = {6, 7, 10, 34, 35, 36, 37, 50, 118, 119, 120, 121, 127, 143}
CALIB_FR = [(3, 0), (0, 0), (6, 0), (6, 4), (6, 10), (6, 16), (10, 4), (10, 12), (54, 2), (60, 2), (68, 3), (72, 5)]
L_INIT = dict(hip=6.0, sh=14.5, th=13.6, sn=13.8, ft=7.8, ua=9.2, fa=9.0, hd=2.6, A0=7.0, B0=11.0, hx=0.0, hy=1.0, hz=8.4, staff=45.0)


def T_(a):
    return torch.tensor(np.asarray(a)).float()


def un(v):
    return v / v.norm(dim=-1, keepdim=True).clamp(min=1e-6)


def cr(a, b):
    return torch.linalg.cross(a, b, dim=-1)


def dt(a, b):
    return (a * b).sum(-1)


def relu(v):
    return v.clamp(min=0)


def frame6(v):
    x = un(v[..., :3])
    z = v[..., 3:]
    z = un(z - x * dt(z, x)[..., None])
    return torch.stack([x, cr(z, x), z], -1)


def mul(R, v):
    return torch.einsum("sij,j->si", R, v) if v.dim() == 1 else torch.einsum("sij,sj->si", R, v)


def _ensure_sprite_cache(work: Path, game_dir: Path | None = None, force: bool = False) -> Path:
    cache_dir = work / "all"
    done_marker = cache_dir / ".done"
    if not force and done_marker.is_file() and (cache_dir / "im.npy").is_file() and (cache_dir / "amap.npy").is_file():
        return cache_dir

    cache_dir.mkdir(parents=True, exist_ok=True)
    t0 = time.time()
    bank = None
    groups = []
    for v in range(6):
        bank, byid, _ = open_bank_and_groups(f"Soldier B0{v}.rhs", game_dir)
        groups.append(byid)
    assert bank is not None

    AN = [3, 0, 1, 5, 6, 7, 8, 9, 10, 11, 12] + list(range(50, 80))
    AN += [a for a in sorted(groups[0]) if a not in AN]
    seen: dict[int, tuple] = {}
    key: list[tuple[int, int, int]] = []
    amap: dict[str, int] = {}
    base = min(f[0] for a in groups[0] for q in groups[0][a] for f in q["frames"])
    for a in AN:
        if a not in groups[0]:
            continue
        for k in range(len(groups[0][a][8]["frames"])):
            t = tuple(groups[0][a][d]["frames"][k][0] for d in range(16))
            i = t[8] - base
            if i not in seen:
                seen[i] = t
                key.append((a, k, i))
            amap[f"{a}_{k}"] = i

    x0, y0, W, H = 70, 45, 160, 150
    im_tmp = cache_dir / "im.tmp.npy"
    im = open_memmap(im_tmp, "w+", np.uint8, (len(key), 16, H, W, 18))
    al = np.zeros((len(key), 16, H, W), np.uint8)
    for n, (a, k, _i) in enumerate(key):
        for d in range(16):
            cells = [decode_cell(bank, groups[v][a][d]["frames"][k], x0, y0, W, H) for v in range(6)]
            im[n, d] = np.concatenate([x[..., :3] for x in cells], -1)
            al[n, d] = cells[0][..., 3]
    im.flush()
    del im
    os.replace(im_tmp, cache_dir / "im.npy")
    np.save(cache_dir / "al.npy", al)
    np.save(cache_dir / "key.npy", np.array(key))
    np.save(cache_dir / "amap.npy", np.array(list(amap.items())))
    done_marker.write_text(f"{len(key)} pictures {len(amap)} entries\n")
    print(f"[fit:soldier_b] cached {len(key)} distinct pictures across 6 liveries in {time.time() - t0:.1f}s", flush=True)
    return cache_dir


def _build_blobs_spec():
    two = lambda *c: np.array(c) / 255.0
    COAT, _HEM, PLATE, PAUL, HELM, VISOR, VAMB, LEGS, BOOT, STEEL, GRIP = [
        two(*c)
        for c in (
            (165, 195, 215, 205, 5, 5),
            (235, 235, 235, 235, 215, 215),
            (150, 150, 140, 85, 80, 70),
            (175, 188, 188, 100, 98, 90),
            (135, 135, 125) * 2,
            (60, 58, 52) * 2,
            (150, 130, 85, 72, 56, 42),
            (125, 120, 100, 75, 70, 58),
            (165, 155, 115, 110, 104, 88),
            (190, 185, 178) * 2,
            (75, 55, 40) * 2,
        )
    ]
    BL = []

    def hang(f, x, y, z, r, c, both=True):
        for q in ((-1, 1) if both and x else (1,)):
            BL.append((f, (q * x, y, z), r, c, len(BL) - 1 if q == 1 and both and x else -1))

    def chain(a, b, n, r0, r1, c, t0=0.0, t1=1.0):
        for s in "LR":
            for k in range(n):
                t = t0 + (t1 - t0) * k / max(n - 1, 1)
                BL.append(("L", (a + s, b + s, t), r0 + (r1 - r0) * k / max(n - 1, 1), c, len(BL) - n if s == "R" else -1))

    for z, w, r in ((9.5, 3.0, 3.1), (6.0, 3.2, 3.2), (2.5, 3.6, 3.3), (-1.0, 4.0, 3.4), (-3.6, 4.2, 3.3)):
        for y in (1.8, -1.8):
            hang("P", w * 0.75, y, z, r, COAT)
        hang("P", w + 0.8, 0, z, r * 0.85, COAT)
    for y, z, w, r, c in (
        (2.4, -7.5, 2.6, 3.0, PLATE),
        (-1.8, -7.5, 2.6, 3.0, PLATE),
        (2.8, -3.8, 3.2, 3.2, PLATE),
        (-2.2, -3.8, 3.4, 3.2, PLATE),
        (2.6, 0.2, 2.6, 2.6, COAT),
        (-2.6, 0, 3.6, 2.8, COAT),
        (-1.6, 2.4, 3.4, 2.2, COAT),
        (1.2, 2.4, 2.8, 2.2, COAT),
    ):
        hang("C", w, y, z, r, c)
    hang("C", 5.8, 0, -4.5, 2.6, PLATE)
    hang("C", 5.4, 0.2, 1.0, 2.6, COAT)
    for x, y, z, r in ((0.01, 0.6, 0, 3.9), (0.5, 2.1, 0, 2.9), (-0.5, -1.7, -0.2, 2.9), (1.2, 0.3, -3.0, 2.9)):
        hang("S", x, y, z, r, PAUL)
    for y, z, w, r, c in (
        (1.2, 2.6, 1.2, 2.3, HELM),
        (-1.4, 2.6, 1.2, 2.4, HELM),
        (0, 4.2, 1.1, 2.2, HELM),
        (1.6, -0.2, 1.1, 2.1, HELM),
        (-1.6, -0.2, 1.2, 2.4, HELM),
        (1.2, -3.0, 1.1, 2.1, HELM),
        (-1.4, -3.0, 1.2, 2.4, HELM),
        (3.0, 0.9, 1.0, 0.9, VISOR),
    ):
        hang("H", w, y, z, r, c)
    chain("hi", "kn", 3, 3.1, 2.5, LEGS, 0.3, 0.75)
    chain("hi", "kn", 1, 2.5, 2.5, LEGS, 1.0, 1.0)
    chain("kn", "an", 4, 2.4, 1.9, LEGS, 0.2, 0.85)
    chain("an", "to", 4, 1.9, 1.1, BOOT)
    chain("sh", "el", 2, 2.4, 2.2, PLATE, 0.45, 0.75)
    chain("sh", "el", 1, 2.1, 2.1, VAMB, 1.0, 1.0)
    chain("el", "wr", 3, 2.1, 1.8, VAMB, 0.25, 1.0)
    chain("wr", "ha", 2, 1.8, 1.7, VAMB, 0.4, 1.0)
    return BL, GRIP, STEEL


class SoldierBFitter:
    def __init__(self, fit_dir: Path, *, game_dir: Path | None = None, threads: int = 2, load_shape: bool = True, force_cache: bool = False):
        torch.set_num_threads(max(1, threads))
        self.fit_dir = fit_dir
        self.work = fit_work_dir(fit_dir, "soldier_b")
        self.work.mkdir(parents=True, exist_ok=True)
        cache_dir = _ensure_sprite_cache(self.work, game_dir=game_dir, force=force_cache)

        self.KEY = np.load(cache_dir / "key.npy")
        self.AMAP = {a: int(b) for a, b in np.load(cache_dir / "amap.npy")}
        self.IDX = {int(k[2]): n for n, k in enumerate(self.KEY)}
        self.LEN: dict[int, int] = {}
        for a_ in self.AMAP:
            aa = int(a_.split("_")[0])
            self.LEN[aa] = self.LEN.get(aa, 0) + 1
        self._im = np.load(cache_dir / "im.npy", mmap_mode="r")
        self._al = np.load(cache_dir / "al.npy", mmap_mode="r")

        self.cam = T_([0.6002493, -0.05280079, 0.22576416])
        self.grid = torch.stack(
            torch.meshgrid(torch.arange(GW) + 0.5 - OX, torch.arange(GW) + 0.5 - OY, indexing="xy"), -1
        ).float().reshape(-1, 2)
        self.BG = torch.tensor([0.62, 0.1, 0.62, 0.62, 0.1, 0.62])
        self.TH = torch.arange(16) * np.pi / 8
        self.CO, self.SI = torch.cos(self.TH).float(), torch.sin(self.TH).float()
        self.sc, self.cc = torch.sin(self.cam[0]), torch.cos(self.cam[0])

        BL, GRIP, STEEL = _build_blobs_spec()
        self.BL = BL
        self.NBL = len(BL)
        self.SPEAR = torch.tensor([t > 0.24 for t in np.linspace(0, 1, NS)])[:, None]
        self.STL = T_(STEEL)
        self.MIR = torch.tensor([b[4] for b in BL])
        self.SH = dict(
            L={k: torch.tensor(float(v)) for k, v in L_INIT.items()},
            off=T_([b[1] if b[0] != "L" else (0, 0, b[1][2]) for b in BL]),
            rad=T_([b[2] for b in BL]),
            col=T_([b[3] for b in BL]),
            wood=T_(GRIP),
            wr=torch.tensor(0.75),
        )
        self.OFF0, self.RAD0, self.COL0 = [self.SH[k].clone() for k in ("off", "rad", "col")]
        shape_pt = self.work / "shape.pt"
        if load_shape and shape_pt.is_file():
            self.SH = load_pt(shape_pt)

        ix_ = lambda k: torch.tensor([i for i, b in enumerate(BL) if b[0] == k])
        self.IP, self.IC, self.IS, self.IH, self.IL = map(ix_, "PCSHL")
        self.LA = torch.tensor([I[BL[i][1][0]] for i in self.IL])
        self.LB = torch.tensor([I[BL[i][1][1]] for i in self.IL])
        self.FLIP = T_([-1, 1, 1])
        self.isl = torch.tensor([b[0] == "L" for b in BL])
        self.ORD = torch.cat([self.IP, self.IC, self.IS, self.IH, self.IL])
        self._c: dict = {}
        self._rob: dict[str, list[torch.Tensor]] | None = None

    def bank_id(self, a: int, k: int) -> int:
        return self.AMAP[f"{a}_{k}"]

    def views(self, a: int, k: int, v: int = 0) -> np.ndarray:
        n = self.IDX[self.bank_id(a, k)]
        o = np.zeros((16, GW, GW, 4), np.uint8)
        o[:, 20:170, 15:175, :3] = self._im[n][..., 3 * v : 3 * v + 3]
        o[:, 20:170, 15:175, 3] = self._al[n]
        return o

    def load_fr(self, a: int, k: int):
        if (a, k) not in self._c:
            V = self.views(a, k, 0)
            m = T_(V[..., 3] == 255)
            T = T_(np.concatenate([V[..., :3], self.views(a, k, 3)[..., :3]], -1) / 255.0) * m[..., None] + self.BG * (1 - m[..., None])
            self._c[a, k] = T.reshape(16, -1, 6), m.reshape(16, -1), [torch.tensor(np.flatnonzero(binary_dilation(v.numpy() > 0, iterations=6))) for v in m]
        return self._c[a, k]

    def sym(self, S):
        has = self.MIR >= 0
        m = self.MIR.clamp(min=0)
        o = torch.where(has[:, None], torch.where(self.isl[:, None], S["off"][m], S["off"][m] * self.FLIP), S["off"])
        return o, torch.where(has, S["rad"][m], S["rad"]), torch.where(has[:, None], S["col"][m], S["col"])

    def joints(self, p, S=None):
        LL = (S or self.SH)["L"]
        s_ = p.shape[0]
        g = lambda n: p[:, SL[n]]
        Rp, Rc, Rh = frame6(g("pel")), frame6(g("che")), frame6(g("hea"))
        l = un(g("limb").reshape(s_, 12, 3))
        o = {}
        h = g("root")
        k = 1 + g("sp") * 0.1
        s = h + (Rp[..., 2] * LL["A0"] + Rc[..., 2] * LL["B0"]) * k
        HD = torch.stack([LL["hx"], LL["hy"], LL["hz"]])
        o["pelvis"] = h
        o["chest"] = s
        o["neck"] = s + Rc[..., 2] * 3.0
        o["head"] = s + mul(Rc, HD + g("hof"))
        o["hdf"] = o["head"] + 10 * Rh[..., 1]
        o["hdu"] = o["head"] + 10 * Rh[..., 2]
        for q, c in ((-1, "L"), (1, "R")):
            i = 0 if c == "L" else 3
            o["hi" + c] = h + Rp[..., 0] * q * LL["hip"] / 2
            o["kn" + c] = o["hi" + c] + l[:, i] * LL["th"]
            o["an" + c] = o["kn" + c] + l[:, i + 1] * LL["sn"]
            o["to" + c] = o["an" + c] + l[:, i + 2] * LL["ft"]
            o["sh" + c] = s + Rc[..., 0] * q * LL["sh"] / 2
            o["el" + c] = o["sh" + c] + l[:, i + 6] * LL["ua"]
            o["wr" + c] = o["el" + c] + l[:, i + 7] * LL["fa"]
            o["ha" + c] = o["wr" + c] + l[:, i + 8] * LL["hd"]
        u = un(g("su"))
        m = s + mul(Rc, g("sm"))
        o["bow0"] = m - u * LL["staff"] / 2
        o["bow2"] = m + u * LL["staff"] / 2
        o["bow1"] = m
        return torch.stack([o[n] for n in N], 1), (Rp, Rc, Rh, l)

    def blobs(self, J, F, S=None):
        S = S or self.SH
        off, _, _ = self.sym(S)
        b = lambda ix, R, a: a[:, None] + torch.einsum("sij,bj->sbi", R, off[ix])
        t = off[self.IL][:, 2][None, :, None]
        lf = ((self.IS - self.IS[0]) % 2 == 0)[None, :, None]
        sh = torch.where(lf, J[:, None, I["shL"]], J[:, None, I["shR"]])
        el = torch.where(lf, J[:, None, I["elL"]], J[:, None, I["elR"]])
        sh = sh + un(el - sh) * 1.2
        o = torch.cat(
            [
                b(self.IP, F[0], J[:, I["pelvis"]]),
                b(self.IC, F[1], J[:, I["chest"]]),
                sh + torch.einsum("sij,bj->sbi", F[1], off[self.IS]),
                b(self.IH, F[2], J[:, I["head"]]),
                J[:, self.LA] * (1 - t) + J[:, self.LB] * t,
            ],
            1,
        )
        tt = torch.linspace(0, 1, NS)[None, :, None]
        return torch.cat([o, J[:, I["bow0"]][:, None] * (1 - tt) + J[:, I["bow2"]][:, None] * tt], 1)

    def look_(self, S=None):
        S = S or self.SH
        _, r, c = self.sym(S)
        return torch.cat([r[self.ORD], S["wr"].expand(NS)]), torch.cat([c[self.ORD], torch.where(self.SPEAR, self.STL, S["wood"][None].expand(NS, 6))])

    def proj(self, C, d):
        c, s = self.CO[d][None, :, None], self.SI[d][None, :, None]
        x = C[:, None, :, 0] * c + C[:, None, :, 1] * s
        y = -C[:, None, :, 0] * s + C[:, None, :, 1] * c
        z = C[:, None, :, 2]
        return x + self.cam[1], -(y * self.sc + z * self.cc) + self.cam[2], -y * self.cc + z * self.sc

    def image(self, J, F, d, pick, tau, gam, S=None):
        rad, col = self.look_(S)
        X, Y, Zn = self.proj(self.blobs(J, F, S), d)
        p = self.grid[pick][None, :, :, None]
        n, K, Nb = X.shape
        with torch.no_grad():
            D = ((p[..., 0] - X[:, :, None]) ** 2 + (p[..., 1] - Y[:, :, None]) ** 2).sqrt_().sub_(rad)
            ix = D.topk(KN, -1, largest=False, sorted=False)[1]
        fl = (ix + (torch.arange(n * K).view(n, K, 1, 1) * Nb)).view(-1)
        tk = lambda v: v.reshape(-1)[fl].view(ix.shape)
        X, Y, Zn = tk(X), tk(Y), tk(Zn)
        r = rad[ix]
        D2 = (p[..., 0] - X) ** 2 + (p[..., 1] - Y) ** 2 + 1e-4
        e = (r - D2.sqrt()) / tau
        ls = torch.nn.functional.logsigmoid(-e)
        h = (r**2 - D2).clamp(min=0).add(1e-3).sqrt()
        w = torch.softmax((Zn + h) / gam + 5 * torch.nn.functional.logsigmoid(e + 1.5), -1)
        A = 1 - torch.exp(ls.sum(-1))
        return (w[..., None] * col[ix]).sum(-2) * A[..., None] + self.BG * (1 - A[..., None]), A

    def loss(self, J, F, fr, d, n, tau, gam, fixed=False, S=None):
        T, m, near = self.load_fr(*fr)
        G = torch.Generator().manual_seed(0) if fixed else None
        pick = torch.stack([near[k][torch.randint(len(near[k]), (n,), generator=G)] for k in d])
        dd = torch.tensor(d)
        im, A = self.image(J, F, dd, pick, tau, gam, S)
        return ((im - T[dd[:, None], pick]).abs().mean(-1) + (A - m[dd[:, None], pick]) ** 2).mean((1, 2))

    def natural(self, p, F):
        Rp, Rc, Rh, l = F
        x, cx = Rp[..., 0], Rc[..., 0]
        o = 0
        for i in (0, 3):
            t, s, f = l[:, i], l[:, i + 1], l[:, i + 2]
            q = -1 if i == 0 else 1
            o = o + relu(dt(cr(t, s), x) - 0.02) ** 2 * 6 + relu(-0.55 - dt(t, s)) ** 2 * 3
            xs = un(x - s * dt(x, s)[:, None])
            fw = cr(xs, s)
            o = o + relu(0.45 - dt(f, fw)) ** 2 * 2 + relu(dt(f, s) - 0.75) ** 2 * 3 + relu(-0.45 - dt(f, s)) ** 2 * 3
            o = o + relu(dt(f, xs).abs() - 0.42) ** 2 * 5
            o = o + relu(-0.35 - q * dt(t, x)) ** 2 * 3 + relu(q * dt(t, x) - 0.75) ** 2 + relu(dt(t, Rp[..., 2]) - 0.8) ** 2 * 2 + relu(dt(t, -Rp[..., 1]) - 0.6) ** 2 * 3
            u, f, h = l[:, i + 6], l[:, i + 7], l[:, i + 8]
            o = o + relu(-0.3 - dt(cr(u, f), cx)) ** 2 * 0.5 + relu(-0.75 - dt(u, f)) ** 2 * 3 + relu(0.75 - dt(f, h)) ** 2 * 4 + relu(-0.5 - q * dt(u, cx)) ** 2 * 3 + relu(dt(u, -Rc[..., 1]) - 0.75) ** 2 * 2
        o = o + relu(0.6 - dt(Rp[..., 2], Rc[..., 2])) ** 2 * 4 + relu(0.7 - dt(x, cx)) ** 2 * 4
        o = o + relu(0.6 - dt(Rh[..., 2], Rc[..., 2])) ** 2 * 4 + relu(0.35 - dt(Rh[..., 1], Rc[..., 1])) ** 2 * 4 + relu(0.7 - dt(Rh[..., 0], cx) - 0.35 * relu(0.8 - dt(Rh[..., 1], Rc[..., 1]))) ** 2
        o = o + relu(-self.SH["L"]["hip"] - self.SH["L"]["th"] * dt(l[:, 3] - l[:, 0], x) - self.SH["L"]["sn"] * dt(l[:, 4] - l[:, 1], x) - 0.5) ** 2 * 0.15
        return o + p[:, 57] ** 2 * 0.6 + (p[:, SL["hof"]] ** 2).sum(1) * 0.03

    def extra(self, p, J, hold):
        e = J.new_zeros(J.shape[0])
        u = un(p[:, SL["su"]])
        for h in hold:
            v = J[:, I["ha" + h]] - J[:, I["bow0"]]
            t = dt(v, u)
            e = e + 0.004 * ((v - u * (t.clamp(0.5, 7.5))[:, None]) ** 2).sum(1)
        return e

    def lrs_(self, lr=1.0):
        v = torch.full((NP,), 0.035) * lr
        v[SL["root"]] = 0.16 * lr
        v[SL["sp"]] = 0.1 * lr
        v[SL["hof"]] = 0.05 * lr
        v[SL["sm"]] = 0.1 * lr
        v[SL["su"]] = 0.012 * lr
        return v

    def score(self, P, fr, dirs=range(16), n=900, hold=""):
        o = []
        with torch.no_grad():
            for p in P.split(8):
                J, F = self.joints(p)
                o.append(self.loss(J, F, fr, list(dirs), n, 0.4, 0.8, True) + 0.03 * self.natural(p, F) + self.extra(p, J, hold))
        return torch.cat(o)

    def quick(self, P, fr, dirs=range(16), n=70, tau=1.0, gam=1.5):
        o = []
        with torch.no_grad():
            for p in P.split(48):
                J, F = self.joints(p)
                o.append(self.loss(J, F, fr, list(dirs)[::3], n, tau, gam, True) + 0.03 * self.natural(p, F))
        return torch.cat(o)

    def centre(self, fr):
        T, m, _ = self.load_fr(*fr)
        on = m * 1.0
        wood = (T[..., :3] - T[..., 3:]).abs().max(-1)[0] < 0.16
        on = on * (~wood)
        M = []
        b = []
        for k in range(16):
            denom = on[k].sum().clamp(min=1.0)
            xy = (self.grid * on[k][:, None]).sum(0) / denom
            M += [[self.CO[k], self.SI[k], 0], [self.SI[k] * self.sc, -self.CO[k] * self.sc, -self.cc]]
            b += [xy[0] - self.cam[1], xy[1] - self.cam[2]]
        return torch.linalg.lstsq(torch.tensor(M), torch.tensor(b)[:, None]).solution[:, 0]

    @staticmethod
    def turn(P, ang, ax=0):
        c, s = float(np.cos(ang)), float(np.sin(ang))
        M = T_([[1, 0, 0], [0, c, s], [0, -s, c]] if ax == 0 else [[c, s, 0], [-s, c, 0], [0, 0, 1]])
        P = P.clone()
        for a in list(range(3, 57, 3)) + [64]:
            P[:, a : a + 3] = P[:, a : a + 3] @ M.T
        return P

    def fit(self, P, fr, n, lr=1.0, dirs=range(16), px=300, hold="", staff=None, tau=(1.0, 0.45), gam=(2.0, 0.8), wn=0.03, ks=0.0, dk=2, floor=0.002):
        lrs = self.lrs_(lr)
        P = (P.clone() / lrs).requires_grad_()
        opt = torch.optim.Adam([P], lr=1.0)
        dirs = list(dirs)
        for i in range(n):
            t = i / max(n, 1)
            for g in opt.param_groups:
                g["lr"] = 1 - 0.8 * t
            p = P * lrs
            J, F = self.joints(p)
            e = (
                self.loss(J, F, fr, dirs[i % dk :: dk], px, tau[0] + (tau[1] - tau[0]) * t, gam[0] + (gam[1] - gam[0]) * t)
                + wn * self.natural(p, F)
                + self.extra(p, J, hold)
            )
            if staff is not None:
                e = e + ks * (((J[:, I["bow1"]] - staff[0]) ** 2).sum(1) * 0.01 + (1 - dt(un(p[:, SL["su"]]), staff[1])))
            if floor:
                e = e + floor * sum(relu(-0.3 - J[:, I[n_], 2]) ** 2 for n_ in ("toL", "toR", "anL", "anR"))
            e.sum().backward()
            opt.step()
            opt.zero_grad()
        P = (P * lrs).detach()
        return P, self.score(P, fr, dirs, hold=hold)

    @staticmethod
    def randlimb(P, k, n, gen):
        Q = P[:1].repeat(n, 1)
        Rp, Rc = frame6(P[:1, 3:9])[0], frame6(P[:1, 9:15])[0]
        r = lambda s: torch.randn(n, 3, generator=gen) * s
        if k < 2:
            t = un(un(torch.rand(n, 1, generator=gen) * T_([[0, 1.6, 0]]) + T_([[0, -0.4, -1.0]])) + r(0.3))
            b = torch.rand(n, 1, generator=gen) * 2.2
            x = T_([[1.0, 0, 0]])
            bk = un(cr(t, x.expand(n, 3)))
            s = un(t * torch.cos(b) + bk * torch.sin(b))
            f = un(-bk + 0.3 * s + r(0.15))
            for j, v in enumerate((t, s, f)):
                Q[:, 21 + 9 * k + 3 * j : 24 + 9 * k + 3 * j] = v @ Rp.T
        else:
            q = -1.0 if k == 2 else 1.0
            u = un(r(1.0) + T_([[q * 0.3, 0.2, 0]]))
            f = un(r(1.0) + T_([[-q * 0.2, 0.6, 0.0]]))
            a = 39 + 9 * (k - 2)
            for j, v in enumerate((u, f, f)):
                Q[:, a + 3 * j : a + 3 + 3 * j] = v @ Rc.T
        return Q

    def solve(self, fr, starts, n1=110, n2=200, tops=8, dirs=range(16), limb=2, hold="", **kw):
        gen = torch.Generator().manual_seed(1)
        e = self.quick(starts, fr, dirs)
        o = e.argsort()
        ch = []
        for i in o.tolist():
            if all((self.joints(starts[i : i + 1])[0] - self.joints(starts[j : j + 1])[0]).norm(dim=-1).max() > 5 for j in ch):
                ch.append(i)
            if len(ch) == tops:
                break
        P, s = self.fit(starts[ch], fr, n1, dirs=dirs, px=130, dk=4, lr=1.3, hold=hold, **kw)
        k = s.argsort()
        b = P[k[:2]]
        b = b if len(b) > 1 else b.repeat(2, 1)
        for _ in range(limb):
            c = [b[:1]]
            for a in range(4):
                Q = self.randlimb(b, a, 160, gen)
                v = self.quick(Q, fr, dirs, tau=0.7)
                c.append(Q[v.argsort()[:2]])
            P, s = self.fit(torch.cat([b[1:2]] + c), fr, 80, dirs=dirs, px=130, dk=4, lr=0.9, hold=hold, **kw)
            k = s.argsort()
            b = P[k[:2]]
        P, s = self.fit(b, fr, n2, dirs=dirs, px=380, lr=0.6, hold=hold, **kw)
        k = s.argsort()
        return P[k[0]], s[k[0]].item()

    def stick(self, fr, N0=80000, seed=1, near=None, shadow=1.0):
        torch.manual_seed(seed)
        T, m, _ = self.load_fr(*fr)
        c = T.numpy().reshape(16, GW, GW, 6)
        on = m.numpy().reshape(16, GW, GW) > 0
        eq = on & (abs(c[..., :3] - c[..., 3:]).max(-1) < 0.1)
        hi = c[..., :3].max(-1)
        thin = on & ~np.stack([binary_opening(w, np.ones((3, 3))) for w in on])
        near_ = lambda w: np.minimum(edt(~w), 4) / 4
        bod = np.minimum(np.stack([edt(~w) for w in on]) / 3, 1)

        def mk(w):
            ds = np.stack([near_(x) for x in w])
            Q = np.maximum(np.minimum(ds, 0.75), bod)
            return T_(np.where(ds < Q, ds, Q))

        Qs = mk((eq & (hi > 0.6)) | thin)
        Qw = mk(on) * 0.5
        sh = self.views(*fr)[..., 3] > 0
        SQ = T_(np.stack([np.minimum(edt(~w), 6) / 6 for w in sh]))
        t = torch.linspace(-0.49, 0.49, 56)[None, :, None] * self.SH["L"]["staff"]
        tip = torch.linspace(0, 1, 56) > 0.24
        al = torch.arange(16)

        def sc_(M, U, t=t, tip=tip):
            with torch.no_grad():
                C = M[:, None] + t * un(U)[:, None]
                o = 0
                for q, cc_, w in ((Qw, C[:, ~tip], 0.3), (Qs, C[:, tip], 1.0), (SQ, C * T_([1, 1, 0]), shadow)):
                    X, Y, _ = self.proj(cc_, al)
                    ix = (X + OX).floor().long().clamp(0, GW - 1)
                    iy = (Y + OY).floor().long().clamp(0, GW - 1)
                    o = o + w * q[al[None, :, None], iy, ix].mean((1, 2))
                return o + 0.02 * relu(-0.5 - (C[..., 2].min(1)[0]))

        n = N0
        M = torch.randn(n, 3) * T_([22.0, 22.0, 18.0]) + T_([0, 3, 30.0])
        U = torch.randn(n, 3)
        if near is not None:
            k = n // 2
            M[:k] = near[0] + torch.randn(k, 3) * 3
            U[:k] = near[1] + torch.randn(k, 3) * 0.2
        s = torch.cat([sc_(M[i : i + 2000], U[i : i + 2000], t[:, ::4], tip[::4]) for i in range(0, n, 2000)])
        k = s.argsort()[:600]
        s = sc_(M[k], U[k])
        k = k[s.argsort()[:40]]
        M, U = M[k], un(U[k])
        s = sc_(M, U)
        sg = 1.0
        for _ in range(60):
            M2 = M.repeat(12, 1) + torch.randn(480, 3) * 3 * sg
            U2 = U.repeat(12, 1) + torch.randn(480, 3) * 0.2 * sg
            S_ = torch.cat([s, sc_(M2, U2)])
            M2 = torch.cat([M, M2])
            U2 = torch.cat([U, U2])
            j = S_.reshape(13, -1).argmin(0) * 40 + torch.arange(40)
            M, U, s = M2[j], un(U2[j]), S_[j]
            sg *= 0.94
        b = int(s.argmin())
        return M[b], U[b], float(s[b])

    def put_stick(self, P, M, U):
        P = P.clone()
        J, F = self.joints(P)
        P[:, SL["sm"]] = torch.einsum("sji,sj->si", F[1], M - J[:, I["chest"]])
        P[:, SL["su"]] = U
        return P

    def _load_start_banks(self):
        if self._rob is not None:
            return self._rob

        def from_other(names, J, scale=1.0):
            g = lambda n: T_(J[names.index(n)])
            old = "hd" in names
            h = (g("hiL") + g("hiR")) / 2
            s = (g("shL") + g("shR")) / 2
            sp = un(s - h)
            p = torch.zeros(NP)
            p[SL["root"]] = h * T_([1, 1, scale])
            x = un(g("shR") - g("shL"))
            kx = un(g("hiR") - g("hiL")) if not old else x
            p[3:6] = kx
            p[6:9] = sp
            p[9:12] = x
            p[12:15] = sp
            hd = g("hd" if old else "head")
            if "face" in names:
                f, u = un(g("face")), un(hd - s)
            elif not old and "hdf" not in names:
                f, u = un(cr(sp, x)), un(hd - s)
            else:
                f, u = un(g("hf" if old else "hdf") - hd), un(g("hu" if old else "hdu") - hd)
            x = un(cr(f, u))
            p[15:18] = x
            p[18:21] = cr(x, f)
            for i, (a, b, c) in enumerate(
                (
                    ("hi", "kn", "L"),
                    ("kn", "an", "L"),
                    ("an", "to", "L"),
                    ("hi", "kn", "R"),
                    ("kn", "an", "R"),
                    ("an", "to", "R"),
                    ("sh", "el", "L"),
                    ("el", "wr", "L"),
                    ("wr", "ha", "L"),
                    ("sh", "el", "R"),
                    ("el", "wr", "R"),
                    ("wr", "ha", "R"),
                )
            ):
                p[21 + 3 * i : 24 + 3 * i] = un(g(b + c) - g(a + c))
            p[SL["su"]] = T_([0, 0.3, 1.0])
            return p

        rob: dict[str, list[torch.Tensor]] = {}
        for name, sc_l in (("soldier_a", 1.06), ("littlejohn", 0.92), ("robin", 1.03)):
            path = ART_DIR / name / "poses.npz"
            if not path.is_file():
                continue
            z = np.load(path)
            names = [str(v) for v in z["names"]]
            for k_ in z.files:
                if "_" in k_ and k_[0].isdigit():
                    q_ = from_other(names, z[k_], sc_l)
                    if torch.isfinite(q_).all():
                        rob.setdefault(k_, []).append(q_)
            z.close()
        self._rob = rob
        return rob

    def robin(self, a: int, k: int | None = None):
        rob = self._load_start_banks()
        if k is None:
            v = [q for i in range(99) for q in rob.get(f"{a}_{i}", [])]
            if not v:
                v = [q for i in range(99) for q in rob.get(f"3_{i}", [])]
        else:
            v = rob.get(f"{a}_{k}") or [q for i in range(99) for q in rob.get(f"{a}_{i}", [])] or [q for i in range(99) for q in rob.get(f"3_{i}", [])]
        return torch.stack(v)

    def calibrate(self, steps: int = 700, force: bool = False) -> None:
        shape_pt = self.work / "shape.pt"
        calib_pt = self.work / "calib.pt"
        calib0_pt = self.work / "calib0.pt"
        if not force and shape_pt.is_file() and calib_pt.is_file():
            self.SH = load_pt(shape_pt)
            print(f"[fit:soldier_b] reusing calibration {shape_pt}", flush=True)
            return

        HO = lambda fr: "R" if fr[0] == 68 else "LR"
        t0 = time.time()
        P_list: list[torch.Tensor] = []
        if not force and calib_pt.is_file():
            loaded = load_pt(calib_pt)
            P_list = [loaded[i] for i in range(len(loaded))]
            print(f"[fit:soldier_b] resumed {len(P_list)}/{len(CALIB_FR)} calib frames from {calib_pt}", flush=True)
        elif not force and calib0_pt.is_file():
            loaded = load_pt(calib0_pt)
            P_list = [loaded[i] for i in range(len(loaded))]
            print(f"[fit:soldier_b] resumed {len(P_list)}/{len(CALIB_FR)} calib frames from {calib0_pt}", flush=True)

        for idx in range(len(P_list), len(CALIB_FR)):
            fr = CALIB_FR[idx]
            base = torch.cat([self.robin(fr[0]), self.robin(*fr)])
            M, U, s_stick = min((self.stick(fr, seed=sd) for sd in (1, 2)), key=lambda v: v[2])
            q = [self.put_stick(b[None], M, U)[0] for b in base]
            p, e = self.solve(fr, torch.stack(q), hold=HO(fr), staff=(M, U), ks=0.1)
            P_list.append(p)
            save_pt_atomic(calib0_pt, torch.stack(P_list))
            print(f"[fit:soldier_b] calib frame {idx + 1}/{len(CALIB_FR)} {fr} stick={s_stick:.3f} loss={e:.4f} ({time.time() - t0:.0f}s)", flush=True)

        P = torch.stack(P_list)
        save_pt_atomic(calib_pt, P)

        if steps > 0:
            lrs = self.lrs_(0.5)
            Q = (P / lrs).requires_grad_()
            S = dict(
                L={k: v.clone().requires_grad_() for k, v in self.SH["L"].items()},
                **{k: self.SH[k].clone().requires_grad_() for k in ("off", "rad", "col", "wood", "wr")},
            )
            opt = torch.optim.Adam(
                [
                    {"params": [Q], "b": 1.0},
                    {"params": list(S["L"].values()), "b": 0.02},
                    {"params": [S["off"]], "b": 0.015},
                    {"params": [S["rad"]], "b": 0.01},
                    {"params": [S["col"]], "b": 0.006},
                ],
                lr=1.0,
            )
            W = self.isl[:, None] * T_([[0, 0, 1500.0]]) + (~self.isl)[:, None] * 1.0
            rng = np.random.default_rng(0)
            for i in range(steps):
                t = i / max(steps, 1)
                for g in opt.param_groups:
                    g["lr"] = g["b"] * (1 - 0.85 * t)
                E = 0
                for j in rng.permutation(len(CALIB_FR))[:2]:
                    p = (Q * lrs)[j : j + 1]
                    J, F = self.joints(p, S)
                    k = int(rng.integers(2))
                    E = (
                        E
                        + self.loss(J, F, CALIB_FR[j], list(range(k, 16, 2)), 400, 1.0 - 0.6 * t, 1.8 - 1.2 * t, S=S).sum()
                        + 0.03 * self.natural(p, F).sum()
                        + self.extra(p, J, HO(CALIB_FR[j])).sum()
                        + 0.002 * sum(relu(-0.2 - J[:, I[n_], 2]) ** 2 for n_ in ("toL", "toR", "anL", "anR")).sum()
                    )
                E = (
                    E
                    + 0.003 * sum((S["L"][k] - L_INIT[k]) ** 2 for k in ("hip", "hd", "th", "sn", "ua", "fa", "ft"))
                    + 0.004 * (W * (S["off"] - self.OFF0) ** 2).mean()
                    + 0.1 * ((S["rad"] - self.RAD0) ** 2).mean()
                    + 4.0 * ((S["col"] - self.COL0) ** 2).mean()
                )
                E.backward()
                opt.step()
                opt.zero_grad()
                if i % 100 == 0 or i == steps - 1:
                    print(f"[fit:soldier_b] shape step {i + 1}/{steps} loss={E.item() / 2:.4f} ({time.time() - t0:.0f}s)", flush=True)
            det = lambda v: {k: det(x) for k, x in v.items()} if isinstance(v, dict) else v.detach()
            S = det(S)
            self.SH = S
            save_pt_atomic(shape_pt, S)
            save_pt_atomic(calib_pt, (Q * lrs).detach())
        else:
            save_pt_atomic(shape_pt, self.SH)

    def _load_all_results(self) -> dict:
        allr: dict = {}
        for f in sorted(self.work.glob("res_*.pt")):
            try:
                for i, v in load_pt(f).items():
                    if i not in allr or v[1] < allr[i][1]:
                        allr[i] = v
            except Exception:
                pass
        return allr

    def solve_part(self, part: str, anims: list[int]) -> None:
        out_pt = self.work / f"res_{part}.pt"
        res = load_pt(out_pt) if out_pt.is_file() else {}
        cal = load_pt(self.work / "calib.pt")
        STAND, FIGHT = cal[0], cal[8]
        MID = [I[n] for n in ("chest", "pelvis", "hiL", "hiR", "anL", "anR", "shL", "shR", "knL", "knR")]
        allr = self._load_all_results()
        rob = self._load_start_banks()
        t0 = time.time()

        for a in anims:
            if a not in self.LEN:
                continue
            allr.update(self._load_all_results())
            prev = None
            shadow = 0.0 if a in (35, 36) else 1.0
            floor = 0.0 if a in (35, 36) else 0.002
            for k in range(self.LEN[a]):
                i = self.bank_id(a, k)
                if i in allr:
                    prev = allr[i][0]
                    continue
                nb = [allr[self.bank_id(a, j)][0] for j in range(self.LEN[a]) if self.bank_id(a, j) in allr and self.bank_id(a, j) != i]
                st = FIGHT if 50 <= a < 80 else STAND
                key = f"{a}_{k}"
                base_list = [torch.stack([st] + nb + list(cal) + [v[0] for j, v in allr.items() if j != i])]
                if key in rob:
                    base_list.append(self.robin(a, k))
                if f"{a}_0" in rob:
                    base_list.append(self.robin(a))
                base = torch.cat(base_list)
                cc = self.centre((a, k))
                turned = []
                for y in (-0.5, 0.0, 0.5):
                    b = self.turn(base, y, 2)
                    J = self.joints(b)[0]
                    b[:, :3] += cc - J[:, MID].mean(1)
                    turned.append(b)
                base = torch.cat(turned)
                ref = prev if prev is not None else st
                J = self.joints(ref[None])[0][0]
                go = lambda sd, n0: self.stick((a, k), N0=n0, near=(J[I["bow1"]], un(ref[SL["su"]])), seed=sd, shadow=shadow)
                c = [go(1, 24000)]
                if c[0][2] > 0.185:
                    c.append(go(2, 24000))
                if min(v[2] for v in c) > 0.21:
                    c += [go(3, 80000), go(4, 80000)]
                M, U, q_stick = min(c, key=lambda v: v[2])
                P = self.put_stick(base, M, U)
                p, _ = self.solve((a, k), P, limb=2, staff=(M, U), ks=0.1, n1=80, n2=90, tops=6, floor=floor)
                J = self.joints(p[None])[0][0]
                hold = ""
                for h in "LR":
                    v = J[I["ha" + h]] - J[I["bow0"]]
                    u = un(p[SL["su"]])
                    if (v - u * (v @ u).clamp(0.5, 7.5)).norm().item() < 6.0:
                        hold += h
                q_, e = self.fit(p[None], (a, k), 80, hold=hold, px=400, lr=0.4, staff=(M, U), ks=0.03, tau=(0.6, 0.4), gam=(1.0, 0.7), floor=floor)
                e_val = e.item()
                res[i] = allr[i] = (q_[0], e_val, hold)
                prev = q_[0]
                save_pt_atomic(out_pt, res)
                print(f"[fit:soldier_b:{part}] anim={a} frame={k} id={i} stick={q_stick:.3f} hands={hold or '-'} loss={e_val:.4f} ({time.time() - t0:.0f}s)", flush=True)

    def finish(self, anims: list[int], out_path: Path) -> Path:
        allr = self._load_all_results()
        P = {i: v[0].clone() for i, v in allr.items()}
        HOLD = {i: v[2] for i, v in allr.items()}
        seq = {a: [self.bank_id(a, k) for k in range(self.LEN[a])] for a in anims if a in self.LEN}

        def norm(p):
            p = p.clone()
            for a in (3, 9, 15):
                R = frame6(p[None, a : a + 6])[0]
                p[a : a + 3], p[a + 3 : a + 6] = R[:, 0], R[:, 2]
            for a in list(range(21, 57, 3)) + [64]:
                p[a : a + 3] = un(p[a : a + 3])
            return p

        P = {i: norm(p) for i, p in P.items()}
        J_ = lambda p: self.joints(p[None])[0][0]
        ok = lambda a: a in seq and all(i in P for i in seq[a])

        def cyc(a, keep, legs):
            s = seq[a]
            v = np.array([P[i].numpy() for i in s], float)
            F = np.fft.rfft(v, axis=0)
            G = F.copy()
            F[keep:] = 0
            G[legs:] = 0
            w = np.fft.irfft(F, len(v), axis=0)
            w2 = np.fft.irfft(G, len(v), axis=0)
            w[:, 21:39] = w2[:, 21:39]
            w[:, :3] = w2[:, :3]
            for i in set(s):
                P[i] = norm(T_(np.mean([w[k] for k in range(len(s)) if s[k] == i], 0)))

        for a, kp, lg in ((6, 5, 7), (10, 5, 7), (35, 4, 5), (143, 5, 7)):
            if ok(a):
                cyc(a, kp, lg)

        def soft(ids, nb, c=0.5):
            old = {i: P[i] for i in ids}
            for i in ids:
                P[i] = norm((1 - c) * old[i] + c * sum(old.get(j, P[j]) for j in nb[i]) / len(nb[i]))

        for a in (0, 3, 54):
            if ok(a):
                s = list(dict.fromkeys(seq[a]))
                if len(s) >= 2:
                    soft(s, {i: ([s[k - 1]] if k else [s[1]]) + ([s[k + 1]] if k + 1 < len(s) else [s[-2]]) for k, i in enumerate(s)})

        par: dict = {}

        def find(x):
            while par.setdefault(x, x) != x:
                x = par[x]
            return x

        pos = {(i, s): torch.stack([J_(P[i])[I["an" + s]], J_(P[i])[I["to" + s]]]) for i in P for s in "LR"}
        for a, s in seq.items():
            if a in LOOSE:
                continue
            for i, j in zip(s, s[1:]):
                for q in "LR":
                    if i in P and j in P and i != j and (pos[i, q] - pos[j, q]).norm(dim=1).max() < 1.6 and pos[i, q][:, 2].max() < 4.5:
                        par[find((i, q))] = find((j, q))
        grp: dict = {}
        for k in pos:
            grp.setdefault(find(k), []).append(k)
        goal: dict = {}
        for g_ in grp.values():
            if len(g_) < 2:
                continue
            v = torch.stack([pos[k] for k in g_])
            m = v.median(0)[0]
            sp = (v - m).norm(dim=2).max(1)[0]
            for k, d_ in zip(g_, sp):
                if d_ < 2.2:
                    goal.setdefault(k[0], {})[k[1]] = m

        def pin(p, feet, hold):
            q0 = norm(p)
            d_ = torch.zeros(NP, requires_grad=True)
            M = torch.zeros(NP)
            M[:3] = 5
            for s in feet:
                k = 21 if s == "L" else 30
                M[k : k + 9] = 1
            for s in hold:
                k = 39 if s == "L" else 48
                M[k : k + 9] = 1
            opt = torch.optim.Adam([d_], lr=0.02)
            J0 = J_(q0)
            u_ = un(q0[64:67])
            sw_ = len(hold) == 2 and float((J0[I["haR"]] - J0[I["haL"]]) @ u_) < -3
            for _ in range(220):
                q = (q0 + d_ * M)[None]
                J = self.joints(q)[0]
                e = sum(((J[0, I["an" + s]] - v[0]) ** 2).sum() + ((J[0, I["to" + s]] - v[1]) ** 2).sum() for s, v in feet.items()) + 0.08 * ((J[0] - J0) ** 2).sum(1).mean()
                for s in hold:
                    v = J[0, I["ha" + s]] - J[0, I["bow0"]]
                    u = un(q[0, 64:67])
                    t_ = (v @ u).clamp(1.2, 8.0)
                    e = e + 0.5 * relu((v - u * t_).norm() - 0.5) ** 2
                if len(hold) == 2:
                    a_, b_ = [((J[0, I["ha" + s]] - J[0, I["bow0"]]) @ un(q[0, 64:67])) for s in "RL"]
                    e = e + 0.5 * relu(2.9 - (a_ - b_) * (-1 if sw_ else 1)) ** 2
                e.backward()
                opt.step()
                opt.zero_grad()
            return norm((q0 + d_ * M).detach())

        for i in P:
            h = HOLD.get(i, "")
            if i in goal or h:
                P[i] = pin(P[i], goal.get(i, {}), h)

        NM = N + ["face", "be", "swP", "swT", "swF"]

        def row(p):
            J, F = self.joints(p[None])
            J = J[0]
            h, s = J[I["pelvis"]], J[I["chest"]]
            kink = h + F[0][0][:, 2] * self.SH["L"]["A0"]
            t_ = float(self.SH["L"]["A0"] / (self.SH["L"]["A0"] + self.SH["L"]["B0"]))
            be = (h + s) / 2 + (kink - (h + (s - h) * t_)) * 0.9
            return torch.cat([J, torch.stack([F[2][0][:, 1], be, J[I["bow0"]], J[I["bow2"]], torch.tensor([1.0, 0.0, 0.0])])]).numpy()

        out = {}
        for a, s in seq.items():
            for k, i in enumerate(s):
                if i in P:
                    out[f"{a}_{k}"] = row(P[i]).astype(float)

        save_npz_atomic(out_path, names=np.array(NM), cam=np.array(self.cam.tolist()), **out)
        save_pt_atomic(self.work / "final.pt", P)
        return out_path


def _shard_anims(anims: list[int], fitter: SoldierBFitter, workers: int) -> list[list[int]]:
    prio = [a for a in (3, 0, 1, 5, 6, 10, 54, 60, 68, 72) if a in anims]
    rest = [a for a in anims if a not in prio]
    ordered = prio + rest
    workers = max(1, min(workers, len(ordered)))
    buckets: list[list[int]] = [[] for _ in range(workers)]
    loads = [0] * workers
    for a in ordered:
        idx = min(range(workers), key=lambda i: loads[i])
        buckets[idx].append(a)
        loads[idx] += len({fitter.bank_id(a, k) for k in range(fitter.LEN.get(a, 0))})
    return [b for b in buckets if b]


def generate_soldier_b_poses(
    fit_dir: Path,
    *,
    game_dir: Path | None = None,
    steps: int = 700,
    workers: int = 4,
    threads: int = 2,
    anims: list[int] | None = None,
    force: bool = False,
) -> Path:
    out_path = fit_output_path(fit_dir, "soldier_b")
    drop = read_drop_set("soldier_b")
    _, byid0, _ = open_bank_and_groups("Soldier B00.rhs", game_dir)
    target_anims = sorted(a for a in (anims if anims is not None else byid0.keys()) if a in byid0 and (anims is not None or a not in drop))

    if not force:
        ok, detail = validate_fit("soldier_b", out_path, expected_anims=set(target_anims))
        if ok:
            print(f"[fit:soldier_b] reusing existing {out_path} ({detail})", flush=True)
            return out_path

    fitter = SoldierBFitter(fit_dir, game_dir=game_dir, threads=threads, load_shape=not force, force_cache=False)
    if force:
        for p in fitter.work.glob("res_*.pt"):
            p.unlink(missing_ok=True)
        for name in ("calib0.pt", "calib.pt", "shape.pt", "final.pt"):
            (fitter.work / name).unlink(missing_ok=True)
    fitter.calibrate(steps=steps, force=force)

    shards = _shard_anims(target_anims, fitter, workers)
    if len(shards) <= 1:
        fitter.solve_part("w0", shards[0] if shards else [])
    else:
        gen_py = Path(__file__).resolve().parent / "generate.py"
        env = os.environ.copy()
        env["OMP_NUM_THREADS"] = "1"
        env["OPENBLAS_NUM_THREADS"] = "1"
        if game_dir is not None:
            env["RH_GAME_DIR"] = str(game_dir)
        procs = []
        for idx, shard in enumerate(shards):
            cmd = [
                sys.executable,
                str(gen_py),
                "--_worker",
                "soldier_b",
                "--_part",
                f"w{idx}",
                "--fit-dir",
                str(fit_dir),
                "--threads",
                "1",
                "--anims",
                ",".join(str(a) for a in shard),
            ]
            if game_dir is not None:
                cmd += ["--data", str(game_dir)]
            procs.append((idx, subprocess.Popen(cmd, env=env)))
        failed = []
        for idx, proc in procs:
            rc = proc.wait()
            if rc != 0:
                failed.append((idx, rc))
        if failed:
            raise RuntimeError(f"[fit:soldier_b] worker(s) failed: {failed}")

    fitter.finish(target_anims, out_path)
    ok, detail = validate_fit("soldier_b", out_path, expected_anims=set(target_anims))
    if not ok:
        raise RuntimeError(f"generated {out_path} failed validation: {detail}")
    print(f"[fit:soldier_b] wrote {out_path} ({detail})", flush=True)
    return out_path
