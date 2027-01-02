"""Check a staged model's walk without rendering. Run from the repository root."""
from pathlib import Path
import sys

import numpy as np


def acceleration(poses):
    head = 'head' if 'head' in poses[0] else 'hd'
    names = (head, 'shL', 'shR', 'haL', 'haR', 'anL', 'anR')
    xyz = np.array([[p[k] for k in names] for p in poses])
    delta = np.roll(xyz, 1, 0) + np.roll(xyz, -1, 0) - 2*xyz
    return np.sqrt(np.mean(delta**2))


def check(directory):
    sys.path[:0] = [str(directory), 'tools']
    import model
    from look import byid
    from gait import walk_indices, _RIGID

    z = dict(np.load(directory / 'poses.npz'))
    walk = model.joints
    raw = walk.__wrapped__
    indices = walk_indices(byid)
    keys = [f'6_{i}' for i in range(len(byid[6][0]['frames']))]
    original = [raw(z, keys[indices[key]]) for key in keys]
    frames = [walk(z, key) for key in keys]
    preview = [walk.sample(z, i/60) for i in range(60)]

    def same(a, b):
        assert a.keys() == b.keys()
        assert all(np.allclose(a[k], b[k]) for k in a)

    same(preview[0], walk.sample(z, 1))
    same(walk(z, '3_0'), raw(z, '3_0'))
    for key, index in indices.items():
        same(walk(z, key), frames[index])
    for pose in frames + preview:
        assert all(np.isfinite(v).all() for v in pose.values())
        if 'bowU' in pose and pose['bowF'][0]:
            assert np.isclose(np.linalg.norm(pose['bowU']-pose['bowD']), 46)
            assert np.allclose(pose['haL'], pose['bowG'])
        if 'axis' in pose:
            assert np.isclose(pose['axis'] @ pose['cross'], 0)
    for a, b in _RIGID:
        if a in frames[0] and b in frames[0]:
            lengths = [np.linalg.norm(p[a]-p[b]) for p in frames + preview]
            assert np.ptp(lengths) < 1e-6
    before, after = acceleration(original), acceleration(frames)
    print(f'{directory.name}  {len(indices)} walk references  '
          f'RMS acceleration {before:.3f} to {after:.3f}  ({1-after/before:.1%} reduction)')
    assert after < before


if __name__ == '__main__':
    check(Path(sys.argv[1]).resolve())
