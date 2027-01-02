"""Generate local fit `tuck/robe.npz` from original Friar Tuck sprites + tracked Tuck & Robin poses.

Automates the calibration and robe-volume extraction pipeline from `tuck/calib.py` &
`tuck/robeballs.py` using only tracked repo pose banks (`tools/art/tuck/poses.npz` and
`tools/art/robin/poses.npz`) and the user's game data (`Friar Tuck.rhs`).
"""
from __future__ import annotations

import time
from pathlib import Path

import numpy as np
import torch
from scipy.ndimage import binary_dilation

from common import (
    ART_DIR,
    decode_cell,
    fit_output_path,
    fit_work_dir,
    load_pt,
    open_bank_and_groups,
    save_npz_atomic,
    save_pt_atomic,
    validate_fit,
)

FR = [(3, 0), (0, 0), (6, 0), (6, 5), (6, 11), (10, 4), (10, 12), (14, 0), (54, 0), (59, 3), (70, 4), (126, 3)]
HD = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 0]
N = (
    ["pelvis", "chest", "neck", "head", "hdf", "hdu"]
    + [j + s for s in "LR" for j in ("sh", "el", "wr", "ha", "hi", "kn", "an", "to")]
    + ["bow0", "bow1", "bow2", "peu", "chu", "cnL", "cnR"]
)
I = {n: i for i, n in enumerate(N)}
GW, OX, OY = 190, 95, 125
KN = 16
L_INIT = dict(
    hip=10.76,
    sh=14.83,
    th=8.0,
    sn=11.15,
    ft=6.39,
    ua=7.75,
    fa=6.62,
    hd=4.07,
    A0=6.0,
    B0=7.77,
    by=-1.6,
    hx=0.0,
    hy=-0.8,
    hz=5.3,
    staff=19.5,
    gr=4.5,
)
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


def smst(x):
    x = x.clamp(0, 1)
    return x * x * (3 - 2 * x)


def frame6(v):
    x = un(v[..., :3])
    z = v[..., 3:]
    z = un(z - x * dt(z, x)[..., None])
    return torch.stack([x, cr(z, x), z], -1)


def mul(R, v):
    return torch.einsum("sij,j->si", R, v) if v.dim() == 1 else torch.einsum("sij,sj->si", R, v)


def _build_blobs_spec():
    ROBE, ROBL, PANEL, BELLY, MANT, HOOD, _DARK, SLV, SKIN, PALE, HAIR, ROPE, WOOD, SILV = [
        np.array(c) / 255.0
        for c in (
            (120, 64, 6),
            (92, 46, 3),
            (100, 68, 18),
            (150, 85, 10),
            (110, 72, 20),
            (84, 46, 8),
            (30, 14, 2),
            (100, 54, 6),
            (228, 186, 130),
            (245, 215, 175),
            (120, 70, 24),
            (225, 180, 100),
            (224, 180, 116),
            (190, 184, 178),
        )
    ]
    BL = []

    def hang(f, x, y, z, r, c, both=True):
        if f == "P":
            z -= 19.9
        if f == "C":
            z -= 33.67
            y += 1.58
        for q in ((-1, 1) if both and x else (1,)):
            BL.append((f, (q * x, y, z), r, c, len(BL) - 1 if q == 1 and both and x else -1))

    def limb(a, b, t, x, y, r, c):
        for q, s in ((-1, "L"), (1, "R")):
            BL.append(("L", (a + s, b + s, t, q * x, y), r, c, len(BL) - 1 if q == 1 else -1))

    for x, y, z, r, c in (
        (4.8, 4.2, 22.5, 5.6, ROBE),
        (4.8, -3.4, 22.5, 5.6, ROBE),
        (0, -4, 22.5, 5.6, ROBE),
        (0, 5, 22.5, 5.5, PANEL),
        (0, 0, 20, 7, ROBE),
    ):
        hang("P", x, y, z, r, c)
    for t, y, r, c in ((0.35, 4.0, 6.6, ROBE), (0.35, -4.3, 6.5, ROBE), (0.9, 4.3, 6.7, ROBE), (0.9, -4.2, 6.7, ROBE)):
        limb("hi", "kn", t, 0.3, y, r, c)
    for t, y, r, c in ((0.35, 3.9, 6.0, ROBL), (0.35, -3.7, 6.0, ROBL), (0.6, 3.3, 5.4, ROBL), (0.6, -3.2, 5.4, ROBL)):
        limb("kn", "an", t, 0.2, y, r, c)
    limb("kn", "an", 0.85, 0, 0, 1.9, SKIN)
    limb("kn", "an", 1.0, 0, 0, 1.9, SKIN)
    for t in (-0.3, 0.1, 0.5, 0.9):
        limb("an", "to", t, 0, 0, 1.7, SKIN if t > 0 else SLV)
    for x, y, z, r, c in (
        (4.2, 2.8, 29, 5.5, BELLY),
        (4.4, -2.4, 29, 5.4, BELLY),
        (0, 4.4, 29, 5.2, BELLY),
        (3.6, 0.8, 33, 5.0, MANT),
        (3.8, -3, 33, 4.6, MANT),
        (0, 3, 32.6, 4.4, MANT),
    ):
        hang("C", x, y, z, r, c)
    for x, y, z, r in ((3.9, -5, 36.2, 2.7), (0, -6.6, 35.4, 2.8), (4.4, -1.4, 36.8, 1.8), (2.6, -6.2, 38.3, 1.7), (0, -6.8, 38.6, 1.7)):
        hang("C", x, y, z, r, HOOD)
    for a in np.arange(12) * 30 + 15:
        if np.cos(np.radians(a)) > 0:
            hang("B", 10.3 * np.cos(np.radians(a)), 0.75 + 9.6 * np.sin(np.radians(a)), 26.7 - 19.9, 0.75, ROPE)
    hang("C", 0, 9.6, 30.8, 0.9, PALE)
    hang("C", 1.4, 9.4, 31.1, 0.6, PALE)
    hang("C", 0, 10.2, 28.9, 0.8, PALE)
    for x, y, z, r, c in (
        (0, 0.6, -1.6, 3.1, SKIN),
        (0, 1.5, 0.2, 2.6, SKIN),
        (0, -0.4, 0.9, 2.9, PALE),
        (0, -1.2, -1.2, 3.0, HAIR),
        (0, 3.2, -0.5, 0.9, PALE),
    ):
        hang("H", x, y, z, r, c)
    for t, r in ((0.0, 2.6), (0.35, 3.0), (0.75, 3.1)):
        limb("sh", "el", t, 0, 0, r, SLV)
    for t, r in ((0.15, 3.1), (0.5, 3.2), (0.85, 3.2)):
        limb("el", "wr", t, 0, 0, r, SLV)
    limb("wr", "ha", 0.25, 0, 0, 1.45, SKIN)
    limb("wr", "ha", 0.7, 0, 0, 1.5, PALE)
    limb("wr", "ha", 1.1, 0, 0, 1.2, SKIN)
    NTAS = 7
    for z in (23.5, 20, 16.5):
        hang("P", -11.6, 1.0, z, 0.75, ROPE, False)
    for t in (0.35, 0.62):
        limb("kn", "an", t, 0, 0, 1.9, SKIN)
    return BL, NTAS, SKIN, ROBL, WOOD, SILV


def _extract_robe_balls(BL, NTAS, SKIN, S, sym_fn) -> np.ndarray:
    o, r, _ = sym_fn(S)
    nbl = len(BL)
    leg = {"hi": 0, "kn": 1}
    rows = []
    for i, b in enumerate(BL):
        if nbl - NTAS <= i:
            continue
        if b[0] == "P":
            rows.append([0, *o[i].tolist(), r[i].item()])
        if b[0] == "L" and b[1][0][:2] in leg and tuple(b[3]) != tuple(SKIN):
            rows.append([(1 if b[1][0][-1] == "L" else 3) + leg[b[1][0][:2]], *o[i].tolist(), r[i].item()])
    return np.asarray(rows, dtype=float)


def generate_tuck_robe(
    fit_dir: Path,
    *,
    game_dir: Path | None = None,
    steps: int = 700,
    threads: int = 2,
    force: bool = False,
) -> Path:
    out_path = fit_output_path(fit_dir, "tuck")
    if not force:
        ok, detail = validate_fit("tuck", out_path)
        if ok:
            print(f"[fit:tuck] reusing existing {out_path} ({detail})", flush=True)
            return out_path

    torch.set_num_threads(max(1, threads))
    work = fit_work_dir(fit_dir, "tuck")
    work.mkdir(parents=True, exist_ok=True)
    bank, byid, _ = open_bank_and_groups("Friar Tuck.rhs", game_dir)

    BL, NTAS, SKIN, ROBL, WOOD, SILV = _build_blobs_spec()
    NS, NBL = 26, len(BL)
    MIR = torch.tensor([b[4] for b in BL])
    FLIP = T_([-1, 1, 1])

    def sym(S):
        has = MIR >= 0
        m = MIR.clamp(min=0)
        o = torch.where(has[:, None], S["off"][m] * FLIP, S["off"])
        return o, torch.where(has, S["rad"][m], S["rad"]), torch.where(has[:, None], S["col"][m], S["col"])

    SH = dict(
        L={k: torch.tensor(float(v)) for k, v in L_INIT.items()},
        off=T_([b[1] if b[0] != "L" else (b[1][3], b[1][4], b[1][2]) for b in BL]),
        rad=T_([b[2] for b in BL]),
        col=T_([b[3] for b in BL]),
        wood=T_(WOOD),
        wr=torch.tensor(1.0),
    )
    OFF0, RAD0, COL0 = [SH[k].clone() for k in ("off", "rad", "col")]

    shape_pt = work / "shape.pt"
    calib_pt = work / "calib.pt"
    calib0_pt = work / "calib0.pt"
    if not force and shape_pt.is_file():
        S = load_pt(shape_pt)
        if len(S["rad"]) < NBL:
            S.update({k: torch.cat([S[k], SH[k][-NTAS:]]) for k in ("off", "rad", "col")})
        balls = _extract_robe_balls(BL, NTAS, SKIN, S, sym)
        save_npz_atomic(out_path, balls=balls)
        ok, detail = validate_fit("tuck", out_path)
        if ok:
            print(f"[fit:tuck] exported {out_path} from checkpoint {shape_pt} ({detail})", flush=True)
            return out_path

    cam = T_([0.6002493, -0.05280079, 0.22576416])
    grid = torch.stack(
        torch.meshgrid(torch.arange(GW) + 0.5 - OX, torch.arange(GW) + 0.5 - OY, indexing="xy"), -1
    ).float().reshape(-1, 2)
    BG = torch.tensor([0.62, 0.1, 0.62])
    TH = torch.arange(16) * np.pi / 8
    CO, SI = torch.cos(TH).float(), torch.sin(TH).float()
    sc, cc = torch.sin(cam[0]), torch.cos(cam[0])
    ix_ = lambda k: torch.tensor([i for i, b in enumerate(BL) if b[0] == k])
    IP, IC, IH, IL, IB = map(ix_, "PCHLB")
    ARM = torch.tensor([BL[i][1][0][:2] in ("sh", "el", "wr") for i in IL])
    LA = torch.tensor([I[BL[i][1][0]] for i in IL])
    LB = torch.tensor(
        [I[("cn" + BL[i][1][1][-1]) if BL[i][1][0][:2] == "kn" and tuple(BL[i][3]) == tuple(ROBL) else BL[i][1][1]] for i in IL]
    )
    isl = torch.tensor([b[0] == "L" for b in BL])
    ORD = torch.cat([IP, IC, IH, IL, IB])
    HELD = [False]
    HOOK = T_([1.1, 13.0, 3.4])
    _c: dict = {}

    def views(a, k):
        return np.stack([decode_cell(bank, byid[a][d]["frames"][k], 150 - OX, 150 - OY, GW, GW) for d in range(16)])

    def load_fr(a, k):
        if (a, k) not in _c:
            V = views(a, k)
            m = T_(V[..., 3] == 255)
            T = T_(V[..., :3] / 255.0) * m[..., None] + BG * (1 - m[..., None])
            _c[a, k] = T.reshape(16, -1, 3), m.reshape(16, -1), [torch.tensor(np.flatnonzero(binary_dilation(v.numpy() > 0, iterations=6))) for v in m]
        return _c[a, k]

    def joints(p, S=None):
        LL = (S or SH)["L"]
        s_ = p.shape[0]
        g = lambda n: p[:, SL[n]]
        Rp, Rc, Rh = frame6(g("pel")), frame6(g("che")), frame6(g("hea"))
        l = un(g("limb").reshape(s_, 12, 3))
        o = {}
        h = g("root")
        k = 1 + g("sp") * 0.1
        s = h + (Rp[..., 2] * LL["A0"] + Rc[..., 2] * LL["B0"]) * k + Rc[..., 1] * LL["by"]
        HD_v = torch.stack([LL["hx"], LL["hy"], LL["hz"]])
        o["pelvis"] = h
        o["chest"] = s
        o["neck"] = s + Rc[..., 2] * 2.0
        o["peu"] = h + 10 * Rp[..., 2]
        o["chu"] = s + 10 * Rc[..., 2]
        o["head"] = s + mul(Rc, HD_v + g("hof"))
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
        for i, c in ((1, "L"), (4, "R")):
            b = l[:, i]
            dn = -Rp[..., 2]
            w = smst((dt(b, dn) - 0.25) / 0.6)[:, None]
            o["cn" + c] = o["kn" + c] + un(w * b + (1 - w) * (dn + 0.35 * b)) * LL["sn"] * (0.6 + 0.4 * w)
        u = un(g("su"))
        o["bow1"] = o["haR"] - un(l[:, 11]) * 0.6 if HELD[0] else h + mul(Rp, HOOK) + Rp[..., 1] * g("sm")[:, 1:2].clamp(-2, 2)
        k_len = LL["gr"] if HELD[0] else LL["staff"] - 1.5
        o["bow0"] = o["bow1"] - u * k_len
        o["bow2"] = o["bow0"] + u * LL["staff"]
        return torch.stack([o[n] for n in N], 1), (Rp, Rc, Rh, l)

    def blobs(J, F, S=None):
        S = S or SH
        off, _, _ = sym(S)
        b = lambda ix, R, a: a[:, None] + torch.einsum("sij,bj->sbi", R, off[ix])
        t = off[IL][:, 2][None, :, None]
        Aa, Bb = J[:, LA], J[:, LB]
        v = un(Bb - Aa)
        X = torch.where(ARM[None, :, None], F[1][:, None, :, 0], F[0][:, None, :, 0]).expand_as(v)
        X = un(X - v * dt(X, v)[..., None])
        Yy = cr(X, v)
        kb = smst((off[IB][:, 2] + 19.9 - 22) / 9)[None, :, None]
        bel = (1 - kb) * b(IB, F[0], J[:, I["pelvis"]]) + kb * (
            J[:, I["chest"]][:, None] + torch.einsum("sij,bj->sbi", F[1], off[IB] + T_([0, 1.58, -13.77]))
        )
        o = torch.cat(
            [
                b(IP, F[0], J[:, I["pelvis"]]),
                b(IC, F[1], J[:, I["chest"]]),
                b(IH, F[2], J[:, I["head"]]),
                Aa * (1 - t) + Bb * t + X * off[IL][:, 0][None, :, None] + Yy * off[IL][:, 1][None, :, None],
                bel,
            ],
            1,
        )
        tt = torch.linspace(0, 1, NS)[None, :, None]
        return torch.cat([o, J[:, I["bow0"]][:, None] * (1 - tt) + J[:, I["bow2"]][:, None] * tt], 1)

    def look_(S=None):
        S = S or SH
        _, r, c = sym(S)
        w = torch.linspace(0, 1, NS)
        rr = torch.where(w > 0.84, 1.5, 0.8) * S["wr"]
        return torch.cat([r[ORD], rr]), torch.cat([c[ORD], torch.where(w[:, None] > 0.84, T_(SILV)[None], S["wood"][None])])

    def proj(C, d):
        c, s = CO[d][None, :, None], SI[d][None, :, None]
        x = C[:, None, :, 0] * c + C[:, None, :, 1] * s
        y = -C[:, None, :, 0] * s + C[:, None, :, 1] * c
        z = C[:, None, :, 2]
        return x + cam[1], -(y * sc + z * cc) + cam[2], -y * cc + z * sc

    def image(J, F, d, pick, tau, gam, S=None):
        rad, col = look_(S)
        X, Y, Zn = proj(blobs(J, F, S), d)
        p = grid[pick][None, :, :, None]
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
        return (w[..., None] * col[ix]).sum(-2) * A[..., None] + BG * (1 - A[..., None]), A

    def loss(J, F, fr, d, n, tau, gam, fixed=False, S=None):
        T, m, near = load_fr(*fr)
        G = torch.Generator().manual_seed(0) if fixed else None
        pick = torch.stack([near[k][torch.randint(len(near[k]), (n,), generator=G)] for k in d])
        dd = torch.tensor(d)
        im, A = image(J, F, dd, pick, tau, gam, S)
        M = m[dd[:, None], pick]
        return ((im - T[dd[:, None], pick]).abs().mean(-1) + (A - M) ** 2).mean((1, 2))

    def natural(p, F):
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
        o = o + relu(-SH["L"]["hip"] - SH["L"]["th"] * dt(l[:, 3] - l[:, 0], x) - SH["L"]["sn"] * dt(l[:, 4] - l[:, 1], x) - 0.5) ** 2 * 0.15
        o = o + 0.7 * (1 - dt(Rh[..., 0], cx)) + 0.7 * (1 - dt(Rh[..., 1], Rc[..., 1]))
        su = un(p[:, SL["su"]])
        if not HELD[0]:
            o = o + relu(0.55 - dt(su, Rp[..., 2])) ** 2 * 3 + relu(dt(su, Rp[..., 1]) - 0.12) ** 2 * 12 + relu(dt(su, x).abs() - 0.3) ** 2 * 4
        return o + p[:, 57] ** 2 * 0.6 + (p[:, SL["hof"]] ** 2).sum(1) * 0.03

    def lrs_(lr=1.0):
        v = torch.full((NP,), 0.035) * lr
        v[SL["root"]] = 0.16 * lr
        v[SL["sp"]] = 0.1 * lr
        v[SL["hof"]] = 0.05 * lr
        v[SL["sm"]] = 0.1 * lr
        v[SL["su"]] = 0.035 * lr
        return v

    def score(P, fr, dirs=range(16), n=900):
        o = []
        with torch.no_grad():
            for p in P.split(8):
                J, F = joints(p)
                o.append(loss(J, F, fr, list(dirs), n, 0.4, 0.8, True) + 0.03 * natural(p, F))
        return torch.cat(o)

    def quick(P, fr, dirs=range(16), n=70, tau=1.0, gam=1.5):
        o = []
        with torch.no_grad():
            for p in P.split(48):
                J, F = joints(p)
                o.append(loss(J, F, fr, list(dirs)[::3], n, tau, gam, True) + 0.03 * natural(p, F))
        return torch.cat(o)

    def fit(P, fr, n, lr=1.0, dirs=range(16), px=300, tau=(1.0, 0.45), gam=(2.0, 0.8), dk=2):
        lrs = lrs_(lr)
        P = (P.clone() / lrs).requires_grad_()
        opt = torch.optim.Adam([P], lr=1.0)
        dirs = list(dirs)
        for i in range(n):
            t = i / max(n, 1)
            for g in opt.param_groups:
                g["lr"] = 1 - 0.8 * t
            p = P * lrs
            J, F = joints(p)
            e = (
                loss(J, F, fr, dirs[i % dk :: dk], px, tau[0] + (tau[1] - tau[0]) * t, gam[0] + (gam[1] - gam[0]) * t)
                + 0.03 * natural(p, F)
                + 0.002 * sum(relu(-0.3 - J[:, I[n_], 2]) ** 2 for n_ in ("toL", "toR", "anL", "anR"))
            )
            e.sum().backward()
            opt.step()
            opt.zero_grad()
        P = (P * lrs).detach()
        return P, score(P, fr, dirs)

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

    def solve(fr, starts, limb=1, tops=6, n1=70, n2=80):
        gen = torch.Generator().manual_seed(1)
        e = quick(starts, fr)
        o = e.argsort()
        ch = []
        for i in o.tolist():
            if all((joints(starts[i : i + 1])[0] - joints(starts[j : j + 1])[0]).norm(dim=-1).max() > 5 for j in ch):
                ch.append(i)
            if len(ch) == tops:
                break
        P, s = fit(starts[ch], fr, n1, px=130, dk=4, lr=1.3)
        k = s.argsort()
        b = P[k[:2]]
        b = b if len(b) > 1 else b.repeat(2, 1)
        for _ in range(limb):
            c = [b[:1]]
            for a in range(4):
                Q = randlimb(b, a, 160, gen)
                v = quick(Q, fr, tau=0.7)
                c.append(Q[v.argsort()[:1]])
            P, s = fit(torch.cat([b[1:2]] + c), fr, 60, px=130, dk=4, lr=0.9)
            k = s.argsort()
            b = P[k[:2]]
        P, s = fit(b, fr, n2, px=240, lr=0.6)
        k = s.argsort()
        return P[k[0]], s[k[0]].item()

    def from_robin(names, J, scale=0.72):
        g = lambda n: T_(J[names.index(n)])
        h = (g("hiL") + g("hiR")) / 2
        s = (g("shL") + g("shR")) / 2
        sp = un(s - h)
        p = torch.zeros(NP)
        p[SL["root"]] = h * T_([1, 1, scale])
        p[3:6] = un(g("hiR") - g("hiL"))
        p[6:9] = sp
        p[9:12] = un(g("shR") - g("shL"))
        p[12:15] = sp
        hd = g("head")
        if "hdf" in names and np.isfinite(J[names.index("hdf")]).all():
            f, u = un(g("hdf") - hd), un(g("hdu") - hd)
        else:
            f = un((g("hatf") - hd) * T_([1, 1, 0]) + T_([0, 0, 0.02]))
            u = T_([0, 0, 1.0])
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
        p[SL["su"]] = T_([0, 0.05, 1.0])
        return p

    rob_z = np.load(ART_DIR / "robin" / "poses.npz")
    rob_names = [str(v) for v in rob_z["names"]]
    ROB = {}
    for k_ in rob_z.files:
        if "_" in k_ and k_[0].isdigit():
            q_ = from_robin(rob_names, rob_z[k_])
            if torch.isfinite(q_).all():
                ROB[k_] = q_

    def robin(a):
        return torch.stack([ROB[f"{a}_{i}"] for i in range(99) if f"{a}_{i}" in ROB])

    tuck_z = np.load(ART_DIR / "tuck" / "poses.npz")
    tuck_names = [str(v) for v in tuck_z["names"]]
    STAND = from_robin(tuck_names, tuck_z["3_0"], 1.0)
    STAND[6:9] = STAND[12:15] = T_([0, 0, 1])

    t0 = time.time()
    P_list: list[torch.Tensor] = []
    if not force and calib_pt.is_file():
        loaded = load_pt(calib_pt)
        P_list = [loaded[i] for i in range(len(loaded))]
        print(f"[fit:tuck] resumed {len(P_list)}/{len(FR)} calibration frames from {calib_pt}", flush=True)
    elif not force and calib0_pt.is_file():
        loaded = load_pt(calib0_pt)
        P_list = [loaded[i] for i in range(len(loaded))]
        print(f"[fit:tuck] resumed {len(P_list)}/{len(FR)} calibration frames from {calib0_pt}", flush=True)

    for idx in range(len(P_list), len(FR)):
        fr, h = FR[idx], HD[idx]
        HELD[0] = bool(h)
        b = robin(fr[0]) if f"{fr[0]}_0" in ROB else robin(3)
        b = torch.cat([STAND[None], b[::2]] + ([torch.stack(P_list)] if P_list else []))
        if h:
            c = [b]
            for u in ((0, 1, 0.5), (0, 1, -0.3)):
                c.append(torch.cat([b[:, :64], T_(u)[None].expand(len(b), 3)], 1))
            b = torch.cat(c)
        p, e = solve(fr, b, limb=0 if fr[0] == 3 else 1, tops=6, n1=70, n2=80)
        P_list.append(p)
        save_pt_atomic(calib0_pt, torch.stack(P_list))
        print(f"[fit:tuck] calib frame {idx + 1}/{len(FR)} {fr} loss={e:.4f} ({time.time() - t0:.0f}s)", flush=True)

    P = torch.stack(P_list)
    save_pt_atomic(calib_pt, P)

    lrs = lrs_(0.5)
    Q = (P / lrs).requires_grad_()
    S = dict(
        L={k: v.clone().requires_grad_() for k, v in SH["L"].items()},
        **{k: SH[k].clone().requires_grad_() for k in ("off", "rad", "col", "wood", "wr")},
    )
    opt = torch.optim.Adam(
        [
            {"params": [Q], "b": 1.0},
            {"params": list(S["L"].values()), "b": 0.02},
            {"params": [S["off"]], "b": 0.015},
            {"params": [S["rad"]], "b": 0.012},
            {"params": [S["col"]], "b": 0.006},
        ],
        lr=1.0,
    )
    W = isl[:, None] * T_([[1.0, 1.0, 300.0]]) + (~isl)[:, None] * 1.0
    rng = np.random.default_rng(0)
    for i in range(steps):
        t = i / max(steps, 1)
        for g in opt.param_groups:
            g["lr"] = g["b"] * (1 - 0.85 * t)
        E = 0
        for j in rng.permutation(len(FR))[:2]:
            HELD[0] = bool(HD[j])
            p = (Q * lrs)[j : j + 1]
            J, F = joints(p, S)
            k = int(rng.integers(2))
            E = (
                E
                + loss(J, F, FR[j], list(range(k, 16, 2)), 400, 1.0 - 0.6 * t, 1.8 - 1.2 * t, S=S).sum()
                + 0.03 * natural(p, F).sum()
                + 0.002 * sum(relu(1.0 - J[:, I[n_], 2]) ** 2 for n_ in ("toL", "toR", "anL", "anR")).sum()
            )
        E = (
            E
            + 0.003 * sum((S["L"][k] - L_INIT[k]) ** 2 for k in L_INIT)
            + 0.002 * (W * (S["off"] - OFF0) ** 2).mean()
            + 0.03 * ((S["rad"] - RAD0) ** 2).mean()
            + 2 * ((S["col"] - COL0) ** 2).mean()
        )
        E.backward()
        opt.step()
        opt.zero_grad()
        if i % 100 == 0 or i == steps - 1:
            print(f"[fit:tuck] shape step {i + 1}/{steps} loss={E.item() / 2:.4f} ({time.time() - t0:.0f}s)", flush=True)

    det = lambda v: {k: det(x) for k, x in v.items()} if isinstance(v, dict) else v.detach()
    S = det(S)
    save_pt_atomic(shape_pt, S)
    save_pt_atomic(calib_pt, (Q * lrs).detach())
    balls = _extract_robe_balls(BL, NTAS, SKIN, S, sym)
    save_npz_atomic(out_path, balls=balls)
    ok, detail = validate_fit("tuck", out_path)
    if not ok:
        raise RuntimeError(f"generated {out_path} failed validation: {detail}")
    print(f"[fit:tuck] wrote {out_path} ({detail}) in {time.time() - t0:.0f}s", flush=True)
    return out_path
