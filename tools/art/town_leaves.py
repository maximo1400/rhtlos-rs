"""Finer leaves for a painted town: the painter's were too large and star-shaped (Leicester, Nottingham).

town_leaves.py NAME PAINTED.png LEAVES OUT.png     (run from the project's root; needs numpy, pillow, scipy, opencv)

LEAVES is the folder quilt_trees.py NAME was run into. Of its leaves, quilted from those of the crossroads, only the fine detail is taken, as
strong as the original's; light and clumps are half the painting's and half the original's. Whole quilted crowns look like hedges.
"""
import sys
from pathlib import Path
import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter
sys.path.insert(0, str(Path(__file__).resolve().parent))
from quilt_trees import CELL, COLUMNS, backdrop

CLUMP = 5        # what is wider than this, in pixels of the painting, is clump and not leaf
STRENGTH = .95


def blur(a, s):
    return gaussian_filter(a, (s, s, 0), truncate=3)


def light(a):
    return a.mean(2, keepdims=True)


def unpacked(folder, name):
    """The quilted leaves in their places, and where they are, at twice the original's size."""
    cover, sheet = Image.open(folder / f'{name}.png'), np.asarray(Image.open(folder / f'{name}.jpg').convert('RGB'))
    grey, k = np.asarray(cover), 2 * CELL
    h, w = grey.shape
    leaves, i = np.zeros((2 * h, 2 * w, 3), np.float32), 0
    for y in range(0, h, CELL):
        for x in range(0, w, CELL):
            if grey[y:y + CELL, x:x + CELL].any():
                to = leaves[2 * y:2 * y + k, 2 * x:2 * x + k]
                to[:] = sheet[i // COLUMNS * k:, i % COLUMNS * k:][:to.shape[0], :to.shape[1]]
                i += 1
    return leaves, np.asarray(cover.resize((2 * w, 2 * h), Image.BICUBIC), np.float32)[..., None] / 255


def main():
    name, painted, folder, out = sys.argv[1:5]
    painting = np.asarray(Image.open(painted).convert('RGB'), np.float32)
    old = Image.fromarray(backdrop(name)).resize(painting.shape[1::-1], Image.LANCZOS)
    old = np.asarray(old, np.float32)
    leaves, cover = unpacked(Path(folder), name)
    inside = (cover > .4).astype(np.float32)
    around = lambda a, s: blur(a * inside, s) / (blur(inside, s) + 1e-3)
    far, own = around(old, CLUMP), around(leaves, CLUMP)
    spread = lambda a, low: np.sqrt(around(light(a - low) ** 2, 14) + 4)
    k = np.minimum(STRENGTH * spread(old, far) / spread(leaves, own), 1.2)
    clumps = (around(painting, CLUMP) + far) / 2
    detail = light(leaves) - light(own)
    new = clumps * np.clip(1 + k * detail / np.maximum(light(own), 12), .15, 2.4) + k / 2 * (leaves - own - detail)
    there = np.clip(blur(cover, 1.2) * 1.6 - .5, 0, 1)
    Image.fromarray((painting + (new - painting) * there + .5).clip(0, 255).astype(np.uint8)).save(out)


if __name__ == '__main__':
    main()
