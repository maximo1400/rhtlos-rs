"""Render the knight's three attacks for review from a staged knight_mh directory.

Run python tools/art/white_hart/knight_combat.py BUILD_DIR from the repository
root. Encode BUILD_DIR/combat/%03d.png at 60 fps. No game timing is changed.
"""
from multiprocessing import get_context
from pathlib import Path
import sys

import numpy as np
from PIL import Image
from scipy.interpolate import CubicSpline

sys.path.insert(0, str(Path(sys.argv[1]).resolve()))
import paint
from model import joints, unit

# Time the wind-up, contact and return separately. Shared images are sampled
# once, except for the kick where the knee follows the same arc back down.
TRACKS = [
    (67, [0, 1, 2, 3, 4, 6, 7, 8, 0], [0, 19, 34, 43, 54, 72, 85, 101, 120]),
    (68, [0, 1, 2, 3, 4, 6, 0], [0, 22, 43, 57, 70, 93, 120]),
    (69, [0, 1, 2, 3, 5, 6, 7, 0], [0, 18, 33, 46, 60, 75, 94, 120]),
]


def make_track(action, indices, times):
    poses = [joints(paint.z, f'{action}_{i}') for i in indices]
    names = tuple(poses[0])
    xyz = np.array([[p[n] for n in names] for p in poses])
    # Clamped ends give all three moves the same stationary guard.
    curve = CubicSpline(times, xyz, bc_type='clamped')
    length = np.linalg.norm(poses[0]['swT'] - poses[0]['swP'])

    def sample(t):
        j = dict(zip(names, curve(t)))
        axis = unit(j['swT'] - j['swP'])
        # Follow the gripping hand through the arc. The free hand releases
        # during the one-handed lunge and returns on the recovery.
        grip = j['haR'] - 3.7 * axis
        j['swP'], j['swT'] = grip, grip + length * axis
        if action != 68:
            j['haL'] = grip + .7 * axis
        for side in 'LR':
            if action == 68 and side == 'L':
                # The free elbow can cross the shoulder-wrist line. Follow
                # its fitted curve instead of flipping the bend direction.
                continue
            hand, shoulder = j['ha'+side], j['sh'+side]
            wrist = hand + 2.8 * unit(j['wr'+side] - hand)
            reach = wrist - shoulder
            d = np.linalg.norm(reach)
            line = unit(reach)
            pole = j['el'+side] - shoulder
            bend = unit(pole - line * (line @ pole))
            # Two-link arm, with the original elbow as the bend guide.
            along = (9.25**2 - 9.15**2 + d*d) / (2*d)
            j['el'+side] = shoulder + along*line + np.sqrt(max(0., 9.25**2-along**2))*bend
            j['wr'+side] = wrist
        j['face'] = unit(j['face'])
        return j

    return sample


tracks = [make_track(*args) for args in TRACKS]
paint.joints = lambda z, i: tracks[i // 120](i % 120)
tones = paint.tones
paint.tones = lambda key, pad: tones(key, pad, [4, 6, 8])


def render(i):
    path = paint.D/'combat'/f'{i:03}.png'
    paint.paint(i, path, 30)
    frame = Image.new('RGB', (1440, 432), '#202436')
    with Image.open(path) as sheet:
        w = sheet.width // 4
        for col, shift in enumerate([60, 0, -60]):
            x = col*w + w//2 + shift
            y = w//2 + 16
            tile = sheet.crop((x-240, y-216, x+240, y+216))
            assert tile.getchannel('A').getbbox() is not None
            frame.paste(tile, (col*480, 0), tile)
    frame.save(path, compress_level=2)


if __name__ == '__main__':
    (paint.D/'combat').mkdir(exist_ok=True)
    with get_context('fork').Pool(10) as pool:
        pool.map(render, range(360), chunksize=1)
