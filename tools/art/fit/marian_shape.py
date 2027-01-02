"""Generate local fit `marian/shape.npz` from original LadyMarian sprites + tracked Robin poses.

Automates the calibration pipeline from `tools/art/marian/calib.py` & `fk.py` using only
repository files (`tools/art/robin/poses.npz`) and the user's game data (`LadyMarian.rhs`).
Intermediate checkpoints (`calib.pt`, `shape.pt`) are saved in `work_dir` for resumption.
"""
from __future__ import annotations

import os
import time
from pathlib import Path

import numpy as np
import torch
from scipy.ndimage import binary_dilation, distance_transform_edt as edt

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

FR = [(3, 0), (3, 3), (6, 0), (6, 3), (6, 7), (6, 12), (6, 16), (10, 3), (10, 9)]
N = ["pelvis", "chest", "neck", "head", "hdf", "hdu"] + [
    j + s for s in "LR" for j in ("sh", "el", "wr", "ha", "hi", "kn", "an", "to")
]
I = {n: i for i, n in enumerate(N)}
GW, OX, OY = 170, 85, 115
NR, NC = 8, 9
UPR, UPC = 2, 2
KN = 14
SK = np.array([0.0, 0.14, 0.3, 0.46, 0.6, 0.74, 0.87, 1.0])
CA = np.radians([-90, -55, -22, 0, 22, 55, 90])
CL_TOP_HALF = np.array([(-2.6, 3.2, 0.5), (-5.8, 2.6, -0.4), (-6.6, 0.2, -0.6), (-4.6, -2.6, 0.6), (0.0, -3.8, 1.4)])
CL_TOP = np.concatenate([CL_TOP_HALF, CL_TOP_HALF[-2::-1] * [-1, 1, 1]])
PAL = dict(
    cloak=(0.32, 0.11, 0.12),
    white=(0.94, 0.92, 0.88),
    lilac=(0.74, 0.66, 0.84),
    lining=(0.55, 0.0, 0.55),
    skin=(0.9, 0.65, 0.32),
    shoe=(0.24, 0.24, 0.45),
    brown=(0.26, 0.1, 0.05),
)
L_INIT = dict(
    hip=4.6,
    sh=10.5,
    th=13.0,
    sn=13.5,
    ft=4.2,
    ua=8.0,
    fa=7.4,
    hd=2.6,
    A0=5.2,
    B0=10.4,
    hx=0.0,
    hy=1.2,
    hz=6.2,
)
SL = dict(
    root=slice(0, 3),
    pel=slice(3, 9),
    che=slice(9, 15),
    hea=slice(15, 21),
    limb=slice(21, 57),
    sp=slice(57, 58),
    hof=slice(58, 61),
    clo=slice(61, 61 + NR * NC * 3),
    wep=slice(61 + NR * NC * 3, 68 + NR * NC * 3),
)
NP = 68 + NR * NC * 3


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


def cloak0():
    g = np.zeros((NR, NC, 3))
    a = np.linspace(-1, 1, NC) * np.radians(125)
    for i in range(NR):
        t = i / (NR - 1)
        wx = 6.6 + 2.2 * t + (2.4 * max(0.0, t - 0.8) / 0.2)
        wy = 5.0 + 0.8 * t
        back = (9.0 * max(0.0, t - 0.72) / 0.28) if t > 0.72 else 0.0
        g[i, :, 0] = wx * np.sin(a)
        g[i, :, 1] = -wy * np.cos(a) - 1.0 - back * np.clip(np.cos(a) + 0.25, 0.0, 1.0)
        g[i, :, 2] = -min(t / 0.86, 1.0) * 36.5
    g[0] = CL_TOP
    return g


def classes(rgb):
    c = rgb.astype(float)
    r, g, b = c[..., 0], c[..., 1], c[..., 2]
    mx = c.max(-1)
    mn = c.min(-1)
    o = np.zeros(c.shape)
    w = np.ones(mx.shape)
    o[:] = PAL["cloak"]
    w[mx < 34] = 0.35
    gown = (mn > 62) & (mx - mn < 0.42 * mx)
    o[gown] = PAL["white"]
    o[gown & (b > g + 10) & (b >= r - 2)] = PAL["lilac"]
    w[gown & (mx < 140)] = 0.6
    o[(b > r + 14) & (b > g + 14) & (mx < 160)] = PAL["shoe"]
    o[(r > 55) & (b > 55) & (g < 0.35 * np.minimum(r, b))] = PAL["lining"]
    o[(r > 150) & (r > b * 1.45) & (g > b * 1.15) & (g < r * 0.93)] = PAL["skin"]
    w[(o == np.array(PAL["shoe"])).all(-1)] = 3
    w[(o == np.array(PAL["skin"])).all(-1)] = 3
    w[(o == np.array(PAL["lining"])).all(-1)] = 1.5
    return o.astype("f"), w.astype("f")


def frame6(v):
    x = un(v[..., :3])
    z = v[..., 3:]
    z = un(z - x * dt(z, x)[..., None])
    return torch.stack([x, cr(z, x), z], -1)


def mul(R, v):
    return torch.einsum("sij,j->si", R, v) if v.dim() == 1 else torch.einsum("sij,sj->si", R, v)


def up(g, k, ax):
    g = g.movedim(ax, 0)
    n = len(g)
    e = torch.cat([2 * g[:1] - g[1:2], g, 2 * g[-1:] - g[-2:-1]])
    o = []
    for i in range(1, n):
        a, b, c, d = e[i - 1], e[i], e[i + 1], e[i + 2]
        for m in range(k):
            t = m / k
            o.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t**3))
    return torch.stack(o + [g[-1]]).movedim(0, ax)


def generate_marian_shape(
    fit_dir: Path,
    *,
    game_dir: Path | None = None,
    steps: int = 800,
    threads: int = 2,
    force: bool = False,
) -> Path:
    out_path = fit_output_path(fit_dir, "marian")
    if not force:
        ok, detail = validate_fit("marian", out_path)
        if ok:
            print(f"[fit:marian] reusing existing {out_path} ({detail})", flush=True)
            return out_path

    torch.set_num_threads(max(1, threads))
    work = fit_work_dir(fit_dir, "marian")
    work.mkdir(parents=True, exist_ok=True)
    bank, byid, _ = open_bank_and_groups("LadyMarian.rhs", game_dir)

    cam = T_([0.6002493, -0.05280079, 0.22576416])
    grid = torch.stack(
        torch.meshgrid(torch.arange(GW) + 0.5 - OX, torch.arange(GW) + 0.5 - OY, indexing="xy"), -1
    ).float().reshape(-1, 2)
    BG = torch.tensor([0.1, 0.75, 0.3])
    TH = torch.arange(16) * np.pi / 8
    CO, SI = torch.cos(TH).float(), torch.sin(TH).float()
    sc, cc = torch.sin(cam[0]), torch.cos(cam[0])
    C_ = lambda n: T_(PAL[n])

    g0 = cloak0()
    SH = dict(
        L={k: torch.tensor(float(v)) for k, v in L_INIT.items()},
        rw=T_([4.4, 4.4, 4.1, 3.9, 3.8, 3.8, 3.9, 4.0]),
        rd=T_([4.2, 4.2, 3.9, 3.7, 3.6, 3.6, 3.8, 3.9]),
        hem=torch.tensor(1.0),
        tw=T_([5.6, 4.2, 3.8, 4.3, 3.8]),
        td=T_([4.6, 3.6, 3.6, 3.9, 3.0]),
        ty=T_([0.3, 0.4, 0.5, 0.4, 0.0]),
        top=T_(CL_TOP),
        row=T_([[np.linalg.norm(g0[i + 1, j] - g0[i, j]) for j in range(NC // 2 + 1)] for i in range(NR - 1)]),
        col=T_([[np.linalg.norm(g0[i, j + 1] - g0[i, j]) for j in range(NC // 2)] for i in range(NR)]),
        thick=torch.tensor(1.7),
        hood=T_(
            [
                (2.2, 0, -1.2, 2.8),
                (2.4, 0.8, 1.2, 2.8),
                (1.6, -1.4, 2.2, 2.7),
                (1.2, 2.4, 2.8, 2.0),
                (2.6, -1.0, -3.0, 2.4),
                (1.2, -2.0, -2.0, 2.8),
                (1.6, 3.4, 1.4, 1.6),
            ]
        ),
        face=T_([(0, 2.4, -1.2, 1.7), (0, 1.8, -2.8, 1.5)]),
    )
    SH0 = {k: ({q: x.clone() for q, x in v.items()} if isinstance(v, dict) else v.clone()) for k, v in SH.items()}

    shape_pt = work / "shape.pt"
    calib_pt = work / "calib.pt"
    if not force and shape_pt.is_file():
        S = load_pt(shape_pt)
        save_npz_atomic(out_path, **{k: S[k].detach().cpu().numpy() for k in ("rw", "rd", "hem", "tw", "td", "ty")})
        ok, detail = validate_fit("marian", out_path)
        if ok:
            print(f"[fit:marian] exported {out_path} from checkpoint {shape_pt} ({detail})", flush=True)
            return out_path

    _c: dict = {}
    FAR: dict = {}
    HID = {118, 120}

    def views(a, k):
        return np.stack([decode_cell(bank, byid[a][d]["frames"][k], 150 - OX, 150 - OY, GW, GW) for d in range(16)])

    def load_fr(a, k):
        if (a, k) not in _c:
            V = views(a, k)
            m = V[..., 3] == 255
            c, w = classes(V[..., :3])
            T = T_(c) * T_(m)[..., None] + BG * (1 - T_(m)[..., None])
            near = []
            far = []
            for d in range(16):
                n = binary_dilation(m[d], iterations=6)
                f = byid[a][d]["frames"][k]
                W, H, _ = bank.decode(f[0])
                x0, y0 = f[2] - 150 + OX, f[3] - 150 + OY
                al = V[d][..., 3] > 0
                cut = np.zeros_like(m[d])
                if a != 36 and al[:, x0].sum() > 7:
                    n[:, :x0] = 0
                    cut[:, :x0] = 1
                if a != 36 and al[:, min(x0 + W - 1, GW - 1)].sum() > 7:
                    n[:, x0 + W :] = 0
                    cut[:, x0 + W :] = 1
                if al[min(y0 + H - 1, GW - 1)].sum() > 9:
                    n[y0 + H :] = 0
                    cut[y0 + H :] = 1
                near.append(torch.tensor(np.flatnonzero(n)))
                far.append(np.minimum(edt(~(m[d] | cut)), 40))
            FAR[a, k] = T_(np.stack(far))[:, None]
            _c[a, k] = (
                T.reshape(16, -1, 3),
                T_(m).reshape(16, -1),
                near,
                T_(np.where(m, w, 0.12 if a in HID else 1.0)).reshape(16, -1),
            )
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
        s = h + (Rp[..., 2] * LL["A0"] + Rc[..., 2] * LL["B0"]) * k
        HD = torch.stack([LL["hx"], LL["hy"], LL["hz"]])
        o["pelvis"] = h
        o["chest"] = s
        o["neck"] = s + Rc[..., 2] * 2.6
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
        return torch.stack([o[n] for n in N], 1), (Rp, Rc, Rh, l)

    def skirt(J, F, S):
        Rp, l = F[0], F[3]
        o = []
        x = Rp[..., 0]
        LL = S["L"]
        T = T_(SK)
        for c, i, q in (("R", 3, 1.0), ("L", 0, -1.0)):
            hi, kn = J[:, I["hi" + c]], J[:, I["kn" + c]]
            t, s = l[:, i], l[:, i + 1]
            u = T * (LL["th"] + LL["sn"])
            on = (u <= LL["th"])[None, :, None]
            p = torch.where(on, hi[:, None] + t[:, None] * u[None, :, None], kn[:, None] + s[:, None] * (u - LL["th"])[None, :, None])
            w = torch.sigmoid((u - LL["th"]) / 1.6)[None, :, None]
            d = un(t[:, None] * (1 - w) + s[:, None] * w)
            p = p + d * (T**4)[None, :, None] * S["hem"]
            side = un(x[:, None] - d * dt(x[:, None], d)[..., None])
            f = cr(d, -side)
            a = T_(CA)
            rng = (
                p[:, :, None]
                + side[:, :, None] * q * torch.cos(a)[None, None, :, None] * S["rw"][None, :, None, None]
                + f[:, :, None] * torch.sin(a)[None, None, :, None] * S["rd"][None, :, None, None]
            )
            o.append(rng)
        R, Lf = o
        b = lambda u, v: torch.cat([u * (1 - t) + v * t for t in (0.25, 0.5, 0.75)], 2)
        return torch.cat([R, b(R[:, :, -1:], Lf[:, :, -1:]), Lf.flip(2), b(Lf[:, :, :1], R[:, :, :1])], 2)

    def body(J, F, S, n=12):
        Rp, Rc = F[0], F[1]
        P, C = J[:, I["pelvis"]], J[:, I["chest"]]
        h = T_([-0.12, 0.22, 0.5, 0.78, 1.02])
        R = Rp[:, None] * (1 - h)[None, :, None, None] + Rc[:, None] * h[None, :, None, None]
        c = P[:, None] + (C - P)[:, None] * h[None, :, None]
        a = torch.arange(n) * 2 * np.pi / n
        X, Y = un(R[..., 0]), un(R[..., 1])
        r = 1.6
        return (
            c[:, :, None]
            + X[:, :, None] * (torch.cos(a)[None, None, :, None] * (S["tw"] - r)[None, :, None, None])
            + Y[:, :, None] * (torch.sin(a)[None, None, :, None] * (S["td"] - r)[None, :, None, None] + S["ty"][None, :, None, None])
        )

    def cloak(p, J):
        return p[:, SL["clo"]].reshape(-1, NR, NC, 3) + J[:, I["chest"]][:, None, None]

    def blobs(p, J, F, S=None):
        S = S or SH
        n = J.shape[0]
        cs, rs, co, ci, no = [], [], [], [], []

        def add(c, r, a, b=None, nn=None):
            k = c.shape[1]
            cs.append(c)
            rs.append(r.expand(k) if torch.is_tensor(r) else torch.full((k,), float(r)))
            a = a if a.dim() == 2 else a[None].expand(k, 3)
            co.append(a)
            ci.append(a if b is None else b[None].expand(k, 3))
            no.append(torch.zeros_like(c) if nn is None else nn)

        sk = up(skirt(J, F, S), 2, 1)
        m = sk.shape[1]
        cen = sk.mean(2, keepdim=True)
        nr = un(sk - cen)
        col = torch.stack([C_("white")] * 20)
        col[[6, 7, 8, 9, 10, 16, 17, 18, 19, 0]] = C_("lilac")
        add((sk - 1.3 * nr).reshape(n, -1, 3), 1.5, col.repeat(m, 1))
        b = body(J, F, S)
        bc = torch.stack([C_("white")] * 12)
        add(b.reshape(n, -1, 3), 1.7, bc.repeat(b.shape[1], 1))
        for c in "LR":
            t = torch.linspace(0, 1, 4)[None, :, None]
            q = lambda a, b_: J[:, I[a + c]][:, None] * (1 - t) + J[:, I[b_ + c]][:, None] * t
            add(q("sh", "el"), 1.6, C_("white"))
            add(q("el", "wr"), 1.5, C_("white"))
            add(q("wr", "ha")[:, 2:], 1.0, C_("skin"))
            add(q("an", "to"), 1.15, C_("shoe"))
        H = J[:, I["head"]]
        Rh = F[2]
        hd = S["hood"]
        both = torch.cat([hd, hd * T_([-1, 1, 1, 1])])
        add(H[:, None] + torch.einsum("sij,bj->sbi", Rh, both[:, :3]), 1.0, C_("cloak"))
        rs[-1] = both[:, 3]
        fa = S["face"]
        add(H[:, None] + torch.einsum("sij,bj->sbi", Rh, fa[:, :3]), 1.0, C_("skin"))
        rs[-1] = fa[:, 3]
        g = up(up(cloak(p, J), UPR, 1), UPC, 2)
        du = torch.zeros_like(g)
        du[:, 1:-1] = g[:, 2:] - g[:, :-2]
        du[:, 0] = g[:, 1] - g[:, 0]
        du[:, -1] = g[:, -1] - g[:, -2]
        dv = torch.zeros_like(g)
        dv[:, :, 1:-1] = g[:, :, 2:] - g[:, :, :-2]
        dv[:, :, 0] = g[:, :, 1] - g[:, :, 0]
        dv[:, :, -1] = g[:, :, -1] - g[:, :, -2]
        add(g.reshape(n, -1, 3), S["thick"], C_("cloak"), C_("lining"), un(cr(du, dv)).reshape(n, -1, 3))
        return torch.cat(cs, 1), torch.cat(rs), torch.cat(co), torch.cat(ci), torch.cat(no, 1)

    def proj(C, d):
        c, s = CO[d][None, :, None], SI[d][None, :, None]
        x = C[:, None, :, 0] * c + C[:, None, :, 1] * s
        y = -C[:, None, :, 0] * s + C[:, None, :, 1] * c
        z = C[:, None, :, 2]
        return x + cam[1], -(y * sc + z * cc) + cam[2], -y * cc + z * sc

    def image(p, J, F, d, pick, tau, gam, S=None):
        C, rad, co, ci, nn = blobs(p, J, F, S)
        X, Y, Zn = proj(C, d)
        q = grid[pick][None, :, :, None]
        n, K, Nb = X.shape
        c, s = CO[d][None, :, None], SI[d][None, :, None]
        face = -(-nn[:, None, :, 0] * s + nn[:, None, :, 1] * c) * cc + nn[:, None, :, 2] * sc
        f = torch.sigmoid(face * 6)[..., None]
        col = co * f + ci * (1 - f)
        with torch.no_grad():
            D = ((q[..., 0] - X[:, :, None]) ** 2 + (q[..., 1] - Y[:, :, None]) ** 2).sqrt_().sub_(rad)
            ix = D.topk(KN, -1, largest=False, sorted=False)[1]
        fl = (ix + (torch.arange(n * K).view(n, K, 1, 1) * Nb)).view(-1)
        tk = lambda v: v.reshape(-1)[fl].view(ix.shape)
        X, Y, Zn = tk(X), tk(Y), tk(Zn)
        r = rad[ix]
        col = col.reshape(-1, 3)[fl].view(*ix.shape, 3)
        D2 = (q[..., 0] - X) ** 2 + (q[..., 1] - Y) ** 2 + 1e-4
        e = (r - D2.sqrt()) / tau
        ls = torch.nn.functional.logsigmoid(-e)
        h = (r**2 - D2).clamp(min=0).add(1e-3).sqrt()
        w = torch.softmax((Zn + h) / gam + 5 * torch.nn.functional.logsigmoid(e + 1.5), -1)
        A = 1 - torch.exp(ls.sum(-1))
        return (w[..., None] * col).sum(-2) * A[..., None] + BG * (1 - A[..., None]), A

    def loss(p, J, F, fr, d, n, tau, gam, fixed=False, S=None):
        T, m, near, w = load_fr(*fr)
        G = torch.Generator().manual_seed(0) if fixed else None
        pick = torch.stack([near[k][torch.randint(len(near[k]), (n,), generator=G)] for k in d])
        dd = torch.tensor(d)
        im, A = image(p, J, F, dd, pick, tau, gam, S)
        ix = (dd[:, None], pick)
        X, Y, _ = proj(blobs(p, J, F, S)[0], dd)
        g = torch.stack([(X + OX) / GW * 2 - 1, (Y + OY) / GW * 2 - 1], -1)
        o = torch.nn.functional.grid_sample(FAR[fr][dd], g.transpose(0, 1), align_corners=False, padding_mode="border")[:, 0]
        return (
            ((im - T[ix]).abs().mean(-1) * w[ix] + (A - m[ix]) ** 2 * (1.0 if fr[0] not in HID else torch.where(m[ix] > 0.5, 1.0, 0.12))).mean((1, 2))
            + 0.05 * (0.3 if fr[0] in HID else 1.0) * relu(o - 0.7).mean((0, 2))
        )

    def cloth(p, J, F, S=None):
        S = S or SH
        g = cloak(p, J)
        C = J[:, I["chest"]]
        top = C[:, None] + torch.einsum("sij,bj->sbi", F[1], S["top"])
        o = 0.12 * ((g[:, 0] - top) ** 2).sum(-1).mean(1)
        row = torch.cat([S["row"], S["row"][:, :-1].flip(1)], 1)
        col = torch.cat([S["col"], S["col"].flip(1)], 1)
        er = (g[:, 1:] - g[:, :-1]).norm(dim=-1)
        ec = (g[:, :, 1:] - g[:, :, :-1]).norm(dim=-1)
        o = o + 0.05 * ((er - row) ** 2).mean((1, 2)) + 0.05 * ((ec - col) ** 2).mean((1, 2))
        o = o + 0.006 * ((g[:, 2:] - 2 * g[:, 1:-1] + g[:, :-2]) ** 2).sum(-1).mean((1, 2))
        o = o + 0.006 * ((g[:, :, 2:] - 2 * g[:, :, 1:-1] + g[:, :, :-2]) ** 2).sum(-1).mean((1, 2))
        o = o + 0.05 * (relu(1.0 - g[..., 2]) ** 2).mean((1, 2))
        h = T_([0.0, 0.33, 0.66, 1.0])
        P_ = J[:, I["pelvis"]]
        ax = torch.cat(
            [C[:, None] * (1 - h)[None, :, None] + P_[:, None] * h[None, :, None]]
            + [
                J[:, I[a + c]][:, None] * (1 - h)[None, :, None] + J[:, I[b + c]][:, None] * h[None, :, None]
                for c in "LR"
                for a, b in (("hi", "kn"), ("kn", "an"))
            ],
            1,
        )
        dd = (g[:, 1:].reshape(len(p), -1, 1, 3) - ax[:, None]).norm(dim=-1)
        return o + 0.06 * (relu(4.8 - dd) ** 2).sum(2).mean(1)

    def natural(p, F):
        Rp, Rc, Rh, l = F
        x, cx = Rp[..., 0], Rc[..., 0]
        o = 0
        for i in (0, 3):
            t, s, f = l[:, i], l[:, i + 1], l[:, i + 2]
            q = -1 if i == 0 else 1
            o = o + relu(dt(cr(t, s), x) - 0.02) ** 2 * 6 + relu(-0.75 - dt(t, s)) ** 2 * 3
            xs = un(x - s * dt(x, s)[:, None])
            fw = cr(xs, s)
            o = (
                o
                + relu(0.45 - dt(f, fw)) ** 2 * 2
                + relu(dt(f, s) - 0.75) ** 2 * 3
                + relu(-0.45 - dt(f, s)) ** 2 * 3
                + relu(dt(f, xs).abs() - 0.35) ** 2 * 5
            )
            o = (
                o
                + relu(-0.06 - q * dt(t, x)) ** 2 * 4
                + relu(-0.1 - q * dt(s, x)) ** 2 * 4
                + relu(q * dt(s, x) - 0.4) ** 2 * 3
                + relu(q * dt(t, x) - 0.4) ** 2 * 3
                + relu(dt(t, Rp[..., 2]) - 0.7) ** 2 * 2
                + relu(dt(t, -Rp[..., 1]) - 0.6) ** 2 * 3
            )
            u, f, h = l[:, i + 6], l[:, i + 7], l[:, i + 8]
            o = (
                o
                + relu(-0.2 - dt(cr(u, f), cx)) ** 2 * 1.0
                + relu(-0.6 - dt(u, f)) ** 2 * 3
                + relu(0.8 - dt(f, h)) ** 2 * 4
                + relu(-0.4 - q * dt(u, cx)) ** 2 * 3
                + relu(dt(u, -Rc[..., 1]) - 0.75) ** 2 * 2
                + relu(q * dt(u, cx) - 0.75) ** 2
            )
        o = o + relu(0.6 - dt(Rp[..., 2], Rc[..., 2])) ** 2 * 4 + relu(0.8 - dt(x, cx)) ** 2 * 4
        o = o + relu(0.55 - dt(Rh[..., 2], Rc[..., 2])) ** 2 * 4 + relu(0.35 - dt(Rh[..., 1], Rc[..., 1])) ** 2 * 4 + relu(0.85 - dt(Rh[..., 0], cx)) ** 2 * 4
        for i, q in ((6, -1), (9, 1)):
            e = q * SH["L"]["sh"] / 2 + dt(l[:, i], cx) * SH["L"]["ua"]
            h = e + dt(l[:, i + 1], cx) * SH["L"]["fa"]
            o = o + 0.025 * relu(5.7 - q * e) ** 2 + 0.025 * relu(5.4 - q * h) ** 2
        return o + p[:, 57] ** 2 * 0.6 + (p[:, SL["hof"]] ** 2).sum(1) * 0.05

    def lrs_(lr=1.0):
        v = torch.full((NP,), 0.035) * lr
        v[SL["root"]] = 0.16 * lr
        v[SL["sp"]] = 0.1 * lr
        v[SL["hof"]] = 0.05 * lr
        v[SL["clo"]] = 0.22 * lr
        v[SL["wep"]] = 0.012 * lr
        return v

    def reg(p, J, F, S=None, floor=0.004):
        return 0.03 * natural(p, F) + cloth(p, J, F, S) * 0.5 + floor * sum(
            relu(0.4 - J[:, I[n_], 2]) ** 2 for n_ in ("toL", "toR", "anL", "anR")
        )

    def score(P, fr, dirs=range(16), n=900, tau=0.4, gam=0.8):
        with torch.no_grad():
            return torch.cat([(lambda J, F: loss(p, J, F, fr, list(dirs), n, tau, gam, True) + reg(p, J, F))(*joints(p)) for p in P.split(4)])

    def quick(P, fr, n=70, tau=1.0, gam=1.5):
        with torch.no_grad():
            return torch.cat([(lambda J, F: loss(p, J, F, fr, list(range(0, 16, 3)), n, tau, gam, True) + reg(p, J, F))(*joints(p)) for p in P.split(24)])

    def fit(P, fr, n, lr=1.0, dirs=range(16), px=300, tau=(1.0, 0.45), gam=(2.0, 0.8), dk=2):
        lrs = lrs_(lr)
        P = (P.clone() / lrs).requires_grad_()
        opt = torch.optim.Adam([P], lr=1.0, betas=(0.85, 0.98))
        dirs = list(dirs)
        for i in range(n):
            t = i / max(n, 1)
            for g in opt.param_groups:
                g["lr"] = 1 - 0.85 * t
            p = P * lrs
            J, F = joints(p)
            e = loss(p, J, F, fr, dirs[i % dk :: dk], px, tau[0] + (tau[1] - tau[0]) * t, gam[0] + (gam[1] - gam[0]) * t) + reg(p, J, F)
            e.sum().backward()
            opt.step()
            opt.zero_grad()
        P = (P * lrs).detach()
        return P, score(P, fr, dirs)

    def mirror_legs(P):
        P = P.clone()
        x = un(P[:, 3:6])
        f = lambda v: v - 2 * x * dt(v, x)[:, None]
        o = P.clone()
        for a in range(3):
            P[:, 21 + 3 * a : 24 + 3 * a] = f(o[:, 30 + 3 * a : 33 + 3 * a])
            P[:, 30 + 3 * a : 33 + 3 * a] = f(o[:, 21 + 3 * a : 24 + 3 * a])
        return P

    def fly(P, ang, sag=0.35):
        o = []
        for a in ang:
            Q = P.clone()
            g = T_(g0).clone()[None].repeat(len(P), 1, 1, 1)
            t = torch.linspace(0, 1, NR)[None, :, None]
            b = a * (1 - sag * t)
            c, s = torch.cos(b), torch.sin(b)
            y, z = g[..., 1].clone(), g[..., 2].clone()
            ys = y * (1 - 0.5 * t * min(a, 1))
            h = -z
            g[..., 1] = ys * c - h * s
            g[..., 2] = -h * c - ys * s * 0.6
            Q[:, SL["clo"]] = g.reshape(len(P), -1) if a else P[:, SL["clo"]]
            o.append(Q)
        return torch.cat(o)

    def from_robin(names, J, scale=0.9):
        g = lambda n: T_(J[names.index(n)])
        h = (g("hiL") + g("hiR")) / 2
        s = (g("shL") + g("shR")) / 2
        sp = un(s - h)
        p = torch.zeros(NP)
        p[-7] = p[-3] = 1.0
        p[SL["root"]] = h * T_([1, 1, scale])
        p[3:6] = un(g("hiR") - g("hiL"))
        p[6:9] = sp
        p[9:12] = un(g("shR") - g("shL"))
        p[12:15] = sp
        hd = g("head")
        f = un(g("hatf") - hd)
        u = un(sp + T_([0, 0, 0.6]))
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
        p[SL["clo"]] = T_(g0).reshape(-1)
        return p

    rob_z = np.load(ART_DIR / "robin" / "poses.npz")
    rob_names = [str(v) for v in rob_z["names"]]

    def robin(a):
        vs = []
        for i in range(99):
            key = f"{a}_{i}"
            if key in rob_z.files:
                q = from_robin(rob_names, rob_z[key])
                if torch.isfinite(q).all():
                    vs.append(q)
        return torch.stack(vs)

    t0 = time.time()
    P_list: list[torch.Tensor] = []
    if not force and calib_pt.is_file():
        loaded = load_pt(calib_pt)
        P_list = [loaded[i] for i in range(len(loaded))]
        print(f"[fit:marian] resumed {len(P_list)}/{len(FR)} calibration frames from {calib_pt}", flush=True)

    for idx in range(len(P_list), len(FR)):
        fr = FR[idx]
        c = torch.cat([robin(fr[0]), robin(3)[:1]] + [q[None] for q in P_list])
        c = torch.cat([c, mirror_legs(c)])
        z = c.clone()
        z[:, 2] -= 3
        c = torch.cat([c, z])
        if fr[0] == 10:
            c = fly(c, (0, 0.6, 1.1))
        s = quick(c, fr)
        c = c[s.argsort()[:5]]
        c, s = fit(c, fr, 120, px=140, dk=4, lr=1.3)
        p, s = fit(c[s.argsort()[:2]], fr, 200, px=300, lr=0.8)
        best = int(s.argmin())
        P_list.append(p[best])
        save_pt_atomic(calib_pt, torch.stack(P_list))
        print(f"[fit:marian] calib frame {idx + 1}/{len(FR)} {fr} loss={s[best].item():.4f} ({time.time() - t0:.0f}s)", flush=True)

    P = torch.stack(P_list)
    lrs = lrs_(0.5)
    Q = (P / lrs).requires_grad_()
    S = {
        k: ({q: x.clone().requires_grad_() for q, x in v.items()} if isinstance(v, dict) else v.clone().requires_grad_())
        for k, v in SH.items()
    }
    b_lrs = dict(rw=0.015, rd=0.015, hem=0.02, tw=0.0, td=0.0, ty=0.01, top=0.012, row=0.015, col=0.015, thick=0.004, hood=0.01, face=0.006)
    opt = torch.optim.Adam(
        [{"params": [Q], "b": 1.0}, {"params": list(S["L"].values()), "b": 0.02}]
        + [{"params": [S[k]], "b": v} for k, v in b_lrs.items()],
        lr=1.0,
    )
    rng = np.random.default_rng(0)
    for i in range(steps):
        t = i / max(steps, 1)
        for g in opt.param_groups:
            g["lr"] = g["b"] * (1 - 0.85 * t)
        E = 0
        for j in rng.permutation(len(FR))[:2]:
            p = (Q * lrs)[j : j + 1]
            J, F = joints(p, S)
            k = int(rng.integers(2))
            E = E + (loss(p, J, F, FR[j], list(range(k, 16, 2)), 380, 1.0 - 0.6 * t, 1.8 - 1.2 * t, S=S) + reg(p, J, F, S)).sum()
        E = E + 0.004 * sum((S["L"][k] - L_INIT[k]) ** 2 for k in L_INIT)
        E = E + sum(
            w * ((S[k] - SH0[k]) ** 2).mean()
            for k, w in dict(rw=0.02, rd=0.02, tw=0.02, td=0.02, ty=0.02, top=0.03, row=0.001, col=0.001, hood=0.02, face=0.05, hem=0.02, thick=0.1).items()
        )
        E = E + 0.02 * ((S["rw"][1:] - S["rw"][:-1]) ** 2).sum() + 0.02 * ((S["rd"][1:] - S["rd"][:-1]) ** 2).sum()
        E.backward()
        opt.step()
        opt.zero_grad()
        if i % 100 == 0 or i == steps - 1:
            print(f"[fit:marian] shape step {i + 1}/{steps} loss={E.item() / 2:.4f} ({time.time() - t0:.0f}s)", flush=True)

    det = lambda v: {k: det(x) for k, x in v.items()} if isinstance(v, dict) else v.detach()
    S = det(S)
    S["top"] = (S["top"] + S["top"].flip(0) * T_([-1, 1, 1])) / 2
    S["L"]["hx"] = S["L"]["hx"] * 0
    save_pt_atomic(shape_pt, S)
    save_pt_atomic(calib_pt, (Q * lrs).detach())
    save_npz_atomic(out_path, **{k: S[k].cpu().numpy() for k in ("rw", "rd", "hem", "tw", "td", "ty")})
    ok, detail = validate_fit("marian", out_path)
    if not ok:
        raise RuntimeError(f"generated {out_path} failed validation: {detail}")
    print(f"[fit:marian] wrote {out_path} ({detail}) in {time.time() - t0:.0f}s", flush=True)
    return out_path
