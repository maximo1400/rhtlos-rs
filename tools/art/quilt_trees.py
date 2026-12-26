"""The trees and bushes painted into the towns' backdrops, quilted anew like Sherwood's crowns (quilt_crowns.py).

quilt_trees.py OUTDIR [NAME...]     (run from the project's root; needs numpy, pillow, scipy, opencv)

quilt_trees.txt outlines the foliage of each map by hand; the original's leaves decide the rest of the edge. OUTDIR gets
    NAME.png   how much of every pixel of the original is foliage, 8-bit grey
    NAME.jpg   the new foliage at twice the size: the CELL-sized squares that hold any, in reading order, COLUMNS a row
and, to look at, NAME_mask.jpg (the original, outlined) and NAME_new.jpg (the whole map with its new trees).
"""
import bz2
import struct
import sys
import zlib
from pathlib import Path
import cv2
import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter as g, find_objects, label, uniform_filter
from scipy.spatial import cKDTree
sys.path.insert(0, str(Path(__file__).resolve().parent))
from quilt_crowns import blur, cut, donors, SpriteBank

SIZE, LAP, GRID = 48, 16, 6   # square, overlap, cells a square is compared by
STEP = SIZE - LAP
CELL, COLUMNS = 128, 8        # of the pictures written


def backdrop(name):
    data = Path(f'game/DATA/Levels/Day/{name}.map').read_bytes()
    w, h, codec, size = struct.unpack('<HHII', data[:12])
    p = np.frombuffer((bz2 if codec == 2 else zlib).decompress(data[12:12 + size]), '<u2')[:w * h].reshape(h, w).astype(int)
    r, gr, b = p >> 11, p >> 5 & 63, p & 31
    return np.dstack([r << 3 | r >> 2, gr << 2 | gr >> 4, b << 3 | b >> 2]).astype(np.uint8)


def outlines():
    """map -> [(kind, scale of the leaves, how colourful they are at least, points)], from quilt_trees.txt."""
    maps, name = {}, None
    for line in (Path(__file__).parent / 'quilt_trees.txt').read_text().splitlines():
        words = line.split('#')[0].split()
        if len(words) == 1:
            name = words[0]
            maps[name] = []
        elif words:
            scale, _, least = words[1].partition(':')
            maps[name].append((words[0], float(scale), float(least or (.7 if words[0] == 'wood' else .6)), np.array([p.split(',') for p in words[2:]], np.int32)))
    return maps


def fringe(im, leaf, room):
    """With the single leaves around a crown: what is unlike the ground beside it."""
    f, disc = cv2.GaussianBlur(im, (0, 0), .7).astype(np.float32), cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (31, 31))
    wide = cv2.dilate(leaf.astype(np.uint8), disc) > 0
    unlike = []
    for part in (leaf, ~wide):
        w = part[..., None].astype(np.float32)
        n = blur(w, 16) + 1e-4
        mean = blur(f * w, 16) / n
        spread = blur((f - mean) ** 2 * w, 16) / n + 40
        unlike.append(((f - mean) ** 2 / spread + np.log(spread)).sum(2) + 50 * (n[..., 0] < .002))
    return leaf | (wide & room & (unlike[1] > unlike[0]))


def foliage(im, shapes):
    """How much of each pixel is foliage, and the scale of its leaves."""
    h, w = im.shape[:2]
    cover, scales = np.zeros((h, w), np.float32), np.zeros((h, w), np.float32)
    soft = cv2.GaussianBlur(im, (0, 0), .9)
    # Leaves and grass are much more colourful than bark, stone, timber and tiles.
    most, least = im.max(2).astype(np.float32), im.min(2).astype(np.float32)
    colourful = cv2.GaussianBlur(most - least, (0, 0), 2) / (cv2.GaussianBlur(most, (0, 0), 2) + 4)
    for kind, scale, least, points in shapes:
        x0, y0 = np.maximum(points.min(0) - 40, 0)
        x1, y1 = np.minimum(points.max(0) + 40, (w, h))
        at = np.s_[y0:y1, x0:x1]
        poly = np.zeros((y1 - y0, x1 - x0), np.uint8)
        cv2.fillPoly(poly, [points - (x0, y0)], 1)
        if kind == 'not':
            cover[at][poly > 0] = 0
            continue
        # The map's edge is no edge of the tree.
        pad = cv2.copyMakeBorder(poly, 40, 40, 40, 40, cv2.BORDER_REPLICATE)
        deep = cv2.distanceTransform(pad, cv2.DIST_L2, 5)[40:-40, 40:-40]
        if kind == 'tree':    # stands before something else: told apart by colour
            guess = np.where(poly == 0, cv2.GC_BGD, np.where(deep > .5 * deep.max(), cv2.GC_FGD, cv2.GC_PR_FGD)).astype(np.uint8)
            cv2.setRNGSeed(1)
            cv2.grabCut(soft[at], guess, None, np.zeros((1, 65)), np.zeros((1, 65)), 4, cv2.GC_INIT_WITH_MASK)
            leaf = fringe(im[at], guess % 2 == 1, poly > 0)
        else:                 # 'wood': all of it, but for trunks and stones
            leaf = poly > 0
        leaf = (leaf & (colourful[at] > least)).astype(np.uint8)
        # Gaps between leaves belong to the crown, single leaves out in the grass do not.
        ring = lambda n: cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (n, n))
        leaf = cv2.morphologyEx(leaf, cv2.MORPH_CLOSE, ring(5))
        leaf = cv2.morphologyEx(leaf, cv2.MORPH_OPEN, ring(3))
        for value, least in ((1, 150), (0, 60)):
            n, parts, stats, _ = cv2.connectedComponentsWithStats((leaf == value).astype(np.uint8), connectivity=4)
            small = np.isin(parts, np.nonzero(stats[:, cv2.CC_STAT_AREA] < least)[0]) & (leaf == value)
            leaf[small & (poly > 0)] = 1 - value
        soft_edge = np.clip(cv2.GaussianBlur(leaf.astype(np.float32), (0, 0), .8) * 1.6 - .3, 0, 1) * np.clip(deep / 3, 0, 1)
        scales[at] = np.where(soft_edge > cover[at], scale, scales[at])
        cover[at] = np.maximum(cover[at], soft_edge)
    return cover, scales


def cells(low, ys, xs):
    """What squares at ys, xs look like from afar: clumps of light and shade, and less of their colour, which is set later."""
    c = SIZE // GRID
    at = np.arange(GRID) * c + c // 2
    f = np.stack([low[ys + dy, xs + dx] for dy in at for dx in at], 1)
    mean = f.mean(1, keepdims=True)
    return (f - .45 * mean).reshape(len(ys), -1)


class Donors:
    """All painted squares of leaves, shrunk to one scale."""
    def __init__(self, scale):
        rng = np.random.default_rng(7)
        self.pictures, feats, where = [], [], []
        for im, cover in donors(SpriteBank()):
            size = (round(im.shape[1] * scale), round(im.shape[0] * scale))
            im = cv2.resize(im, size, interpolation=cv2.INTER_AREA)
            cover = cv2.resize(cover, size, interpolation=cv2.INTER_AREA)
            for flip in (1, -1):
                pic, full = im[:, ::flip].copy(), uniform_filter(cover, SIZE)[:, ::flip]
                c = SIZE // 2
                ys, xs = np.mgrid[0:pic.shape[0] - SIZE:4, 0:pic.shape[1] - SIZE:4].reshape(2, -1)
                ok = full[ys + c, xs + c] > .97
                ys, xs = ys[ok], xs[ok]
                feats.append(cells(blur(pic, 4), ys, xs))
                where.append(np.stack([np.full(len(ys), len(self.pictures)), ys, xs], 1))
                self.pictures.append(pic)
        feats, self.where = np.concatenate(feats), np.concatenate(where)
        self.mean = feats.mean(0)
        self.axes = np.linalg.svd((feats - self.mean)[rng.choice(len(feats), 6000)], full_matrices=False)[2][:20].T
        self.tree = cKDTree((feats - self.mean) @ self.axes)
        # The place in the painting a square is from, the same for its mirror image.
        n, ys, xs = self.where.T
        xs = np.where(n % 2 == 0, xs, np.array([p.shape[1] for p in self.pictures])[n] - SIZE - xs)
        self.spots = np.stack([n // 2, ys // 32, xs // 32], 1)

    def near(self, f):
        """For each of f the distances and indices of the squares most like it, one from a place."""
        for dist, ids in zip(*self.tree.query((f - self.mean) @ self.axes, 400, eps=.3, workers=2)):
            _, first = np.unique(self.spots[ids] @ (1, 100, 10000), return_index=True)
            first = np.sort(first)[:32]
            yield dist[first], ids[first]


def quilt(scene, mask, leaves):
    """New foliage wherever mask is; scene is the original enlarged."""
    pad = SIZE
    H, W = mask.shape
    want = np.pad(scene, ((pad, pad), (pad, pad), (0, 0)), 'edge')
    m = np.pad(mask, pad, 'edge')[..., None]
    around = lambda a, s: blur(a * m, s) / np.maximum(blur(m, s), .01)
    # Outside the crowns their own mean colour, so that edges look for leaves and not for ground.
    low, far = around(want, 4), around(want, 30)
    t = np.clip(blur(m, 4) * 3, 0, 1)
    low = low * t + far * (1 - t)
    out, done, used = np.zeros_like(want), np.zeros(m.shape[:2], bool), {}
    for y in range(pad - LAP, H + 2 * pad - SIZE + 1, STEP):
        xs = np.arange(pad - LAP, W + 2 * pad - SIZE + 1, STEP)
        xs = xs[[m[y:y + SIZE, x:x + SIZE].max() > .02 for x in xs]]
        if not len(xs):
            continue
        for x, (dist, ids) in zip(xs, leaves.near(cells(low, np.full(len(xs), y), xs))):
            here, filled = out[y:y + SIZE, x:x + SIZE], done[y:y + SIZE, x:x + SIZE]
            best = None
            for d, i in zip(dist, ids):
                n, sy, sx = leaves.where[i]
                p = leaves.pictures[n][sy:sy + SIZE, sx:sx + SIZE]
                p = p * np.clip(low[y:y + SIZE, x:x + SIZE].mean((0, 1)) / np.maximum(p.mean((0, 1)), 1), .3, 3) ** .8
                seam = ((p - here)[filled] ** 2).mean() ** .5 if filled.any() else 0
                # A square and its mirror image beside it would show most of all.
                spot = tuple(leaves.spots[i])
                again = sum(1 for (yy, xx) in used.get(spot, ()) if abs(yy - y) + abs(xx - x) < 600)
                score = d / GRID + .35 * seam + 25 * again
                if best is None or score < best[0]:
                    best = (score, p, spot)
            _, p, (n, sy, sx) = best
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    used.setdefault((n, sy + dy, sx + dx), []).append((y, x))
            take = np.ones((SIZE, SIZE), np.float32)
            if filled[:, :LAP].all():
                take[:, :LAP] *= cut(here[:, :LAP], p[:, :LAP])
            if filled[:LAP].all():
                take[:LAP] *= cut(here[:LAP].swapaxes(0, 1), p[:LAP].swapaxes(0, 1)).T
            take = np.where(filled, g(take, .7), 1)[..., None]
            out[y:y + SIZE, x:x + SIZE] = here * (1 - take) + p * take
            filled[:] = True
    # The original's light and colours, and as much contrast in each as its leaves had.
    mean, own = around(want, 14), np.maximum(around(out, 14), 1)
    out = out * np.clip(mean / own, .2, 4)
    grey = lambda a: a.mean(2, keepdims=True)
    spread = lambda a: np.sqrt(around(grey(a - mean) ** 2, 24) + 4)
    # Compared at the original's size, where the finest detail of the new leaves is gone.
    more = np.clip(spread(want) / spread(blur(out, .8)), .6, 1.45)
    # More light and shade of the same colour, not more of a colour.
    out = out * np.clip(1 + (more - 1) * (1 - grey(mean) / np.maximum(grey(out), 1)), .15, 2)
    out = out * np.clip(mean / np.maximum(around(out, 14), 1), .5, 2)
    # Some leaves of the crossroads are bluish green; these only where the old ones were.
    top = lambda a: a[..., :2].max(2)
    out[..., 1] = np.minimum(out[..., 1], out[..., 0] * np.clip(1.6 * mean[..., 1] / np.maximum(mean[..., 0], 1), 1.1, 3) + 8)
    out[..., 2] = np.minimum(out[..., 2], top(out) * np.maximum(1.2 * mean[..., 2] / np.maximum(top(mean), 1), .4) + 4)
    return np.clip(out[pad:-pad, pad:-pad], 0, 255)


def boughs(im, cover):
    """The bark that shows between the leaves: long strokes of little colour."""
    f = cv2.GaussianBlur(im.astype(np.float32), (0, 0), .6)
    most, least = f.max(2), f.min(2)
    bark = ((most - least) / (most + 6) < .45) & (f[..., 0] > f[..., 1] - 6) & (most > 26) & (cover > .3)
    parts, _ = label(bark, np.ones((3, 3)))
    out = np.zeros(cover.shape, np.float32)
    for i, at in enumerate(find_objects(parts), 1):
        one = parts[at] == i
        long = np.hypot(*one.shape)
        if long >= 11 and one.sum() >= 14 and one.sum() / long < 6.5:
            out[at][one] = 1
    return np.clip(g(out, .6) * 1.5, 0, 1)


def clumped(old, new, leaf):
    """The new leaves in the light of the old ones close by: without it a crown loses its clumps and gaps, and looks like a hedge."""
    w = np.clip(enlarged(leaf), 0, 1)[..., None]
    around = lambda a, s: blur(a * w, s) / np.maximum(blur(w, s), .02)
    grey = lambda a: a.mean(2, keepdims=True)
    out = new * np.clip(grey(around(old, 3.2)) / np.maximum(grey(around(new, 3.2)), 4), .25, 2.2) ** .9
    out = np.clip(out * np.clip(around(old, 5) / np.maximum(around(out, 5), 3), .5, 1.8) ** .8, 0, 255)
    # As much light, shade and colour from leaf to leaf as the old ones had, compared at the original's size.
    light = lambda a: (a @ np.array([.35, .5, .15], np.float32))[..., None]
    past, now = light(old), light(out)
    mean, own = around(past, 10), around(now, 10)
    spread = lambda a: np.sqrt(around(a ** 2, 16) + 4)
    lit = np.maximum(mean + (now - own) * np.clip(spread(past - mean) / spread(blur(now, .9) - own), 1, 2.1), 3)
    out *= np.where(lit > 190, 190 + (lit - 190) * .4, lit) / np.maximum(now, 2)
    hue = lambda a: a - light(a)
    strength = lambda a: np.sqrt(around((hue(a) ** 2).sum(2, keepdims=True), 10) + 4)
    return np.clip(light(out) + hue(out) * np.clip(strength(old) / strength(blur(out, .9)), 1, 1.6), 0, 255)


def leafy(cover, new):
    """The edge along the new leaves: bright ones jut out, dark gaps draw back."""
    light = cv2.resize(new, cover.shape[::-1], interpolation=cv2.INTER_AREA).mean(2)
    there = (light > 0).astype(np.float32)
    n = g(there, 6) + 1e-3
    detail = (light - g(light, 6) / n) * there
    detail /= np.sqrt(g(detail ** 2, 12) / n) + 3
    near = g(cover, 1.8)
    edge = np.clip((near - .55) * 2.4 + .5 + .4 * np.clip(detail, -1.5, 1.5), 0, 1)
    return np.maximum(edge, np.clip(near * 10 - 9, 0, 1)) * there


def enlarged(a):
    size = (a.shape[1] * 2, a.shape[0] * 2)
    return cv2.resize(a.astype(np.float32), size, interpolation=cv2.INTER_CUBIC)


def main():
    folder, sets, names = Path(sys.argv[1]), {}, [a for a in sys.argv[2:] if a != '--mask']
    for name, shapes in outlines().items():
        if names and name not in names:
            continue
        im = backdrop(name)
        cover, scales = foliage(im, shapes)
        old, edge = im.copy(), cv2.morphologyEx((cover > .5).astype(np.uint8), cv2.MORPH_GRADIENT, np.ones((2, 2), np.uint8))
        old[edge > 0] = (255, 0, 255)
        Image.fromarray(old).save(folder / f'{name}_mask.jpg', quality=90)
        if '--mask' in sys.argv:
            continue
        big, mask = np.clip(enlarged(im), 0, 255), np.clip(enlarged(cover), 0, 1)
        new = np.zeros_like(big)
        for scale in sorted(set(scales[cover > 0].tolist())):
            if scale not in sets:
                sets[scale] = Donors(scale)
            part = ((scales == scale) & (cover > 0)).astype(np.uint8)
            n, _, boxes, _ = cv2.connectedComponentsWithStats(cv2.dilate(part, np.ones((25, 25), np.uint8)))
            # A little further out as well, for the leaves that jut out of the edge.
            inside = (cv2.resize(part, mask.shape[::-1], interpolation=cv2.INTER_NEAREST) > 0) * mask
            own = cv2.dilate(inside, np.ones((9, 9)))
            for x, y, w, h, _ in boxes[1:]:
                at = np.s_[2 * y:2 * (y + h), 2 * x:2 * (x + w)]
                new[at] = np.where(((inside[at] > 0) | (own[at] > 0) & ~new[at].any(2))[..., None], quilt(big[at], own[at], sets[scale]), new[at])
        bark = boughs(im, cover)
        there = new.any(2, keepdims=True)
        new = np.where(there, np.maximum(clumped(big, new, cover * (1 - bark)), 1), 0)
        cover = leafy(cover, new) * (1 - bark)
        mask = np.clip(enlarged(cover), 0, 1)
        whole = big * (1 - mask[..., None]) + new * mask[..., None]
        Image.fromarray((whole + .5).astype(np.uint8)).save(folder / f'{name}_new.jpg', quality=93)
        write(folder, name, cover, new, mask)


def write(folder, name, cover, new, mask):
    grey = (cover * 255 + .5).astype(np.uint8)
    Image.fromarray(grey).save(folder / f'{name}.png', optimize=True)
    # Around the leaves their colour goes on, for soft edges and a small file.
    solid, known = np.where(mask[..., None] > 0, new, 60), mask > 0
    for s in (2, 6, 18):
        near = g(mask, s)
        fill = (near > .01) & ~known
        solid[fill] = (blur(new * mask[..., None], s)[fill] / near[fill][:, None])
        known |= fill
    h, w = cover.shape
    cut_out = [(y, x) for y in range(0, h, CELL) for x in range(0, w, CELL) if grey[y:y + CELL, x:x + CELL].any()]
    k = 2 * CELL
    sheet = np.full((-(-len(cut_out) // COLUMNS) * k, COLUMNS * k, 3), 60, np.uint8)
    for i, (y, x) in enumerate(cut_out):
        t = np.clip(solid[2 * y:2 * y + k, 2 * x:2 * x + k] + .5, 0, 255).astype(np.uint8)
        t = np.pad(t, ((0, k - t.shape[0]), (0, k - t.shape[1]), (0, 0)), 'edge')
        sheet[i // COLUMNS * k:, i % COLUMNS * k:][:k, :k] = t
    Image.fromarray(sheet).save(folder / f'{name}.jpg', quality=88, optimize=True)
    print(name, len(cut_out), 'squares', [(folder / f'{name}.{e}').stat().st_size // 1000 for e in ('png', 'jpg')], 'KB', flush=True)


if __name__ == '__main__':
    main()
