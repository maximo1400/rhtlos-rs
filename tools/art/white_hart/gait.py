"""Periodic walk sampling for White Hart rigs. Preserve the bank's timing and aliases."""
from functools import wraps
import numpy as np


def walk_indices(byid):
    """Map every pose sharing all 16 walk images to the same walk index."""
    def frames(groups):
        return zip(*(tuple(f[0] for f in g['frames']) for g in groups[:16]))

    indices = {}
    for i, ids in enumerate(frames(byid[6])):
        indices.setdefault(ids, i)
    return {f'{a}_{i}': indices[ids] for a, groups in byid.items()
            for i, ids in enumerate(frames(groups)) if ids in indices}


def _unit(v):
    return v / max(np.linalg.norm(v), 1e-10)


# The original fits also store flags and state bits as xyz triples.
_FLAGS = {'gear', 'special', 'hung', 'bowF', 'swF', 'state'}
_RIGID = [('bow0', 'bow2'), ('swP', 'swT'), ('swG', 'swT'), ('shC', 'shU'),
          ('scA', 'scB'), ('ma0', 'ma1'), ('end', 'ball')]


class _Walk:
    def __init__(self, poses, indices):
        self.poses = poses
        self.names = [k for k, v in poses[0].items()
                      if k not in _FLAGS and np.shape(v) == (3,)]
        tracks = {k: np.stack([p[k] for p in poses]) for k in self.names}
        # Symmetric bow tips can be fitted in either order. Average consistent
        # ends only, or they pass through the grip during the stride.
        if 'bowU' in tracks:
            u, d = tracks['bowU'], tracks['bowD']
            swap = (u-d) @ (u[0]-d[0]) < 0
            u[swap], d[swap] = d[swap], u[swap]
        self.lengths = {}
        for a, b in _RIGID:
            if a in tracks and b in tracks:
                lengths = np.linalg.norm(tracks[b]-tracks[a], axis=1)
                self.lengths[a, b] = np.median(lengths)
        # Solve for one pose per unique image while measuring acceleration on
        # the actual game timeline. This also eases into and out of held frames.
        xyz = np.stack(list(tracks.values()), axis=1)
        _, group = np.unique(indices, return_inverse=True)
        bank = np.eye(group.max()+1)[group]
        accel = np.roll(bank, 1, 0) + np.roll(bank, -1, 0) - 2*bank
        fit = np.linalg.solve(bank.T@bank + 1.6*accel.T@accel, bank.T)
        self.fitted = np.einsum('ij,jkl->ikl', bank@fit, xyz)
        # A continuous preview has no frame-sharing restriction.
        self.modes = np.fft.rfft(xyz, axis=0)[:6] / len(poses)

    def game_pose(self, index):
        return self.restore(index, self.fitted[index].copy())

    def sample(self, phase):
        phase %= 1
        weights = np.array([1., 2., 2., 1.4, .75, .24])
        waves = weights * np.exp(2j*np.pi*phase*np.arange(len(weights)))
        xyz = np.einsum('i,ijk->jk', waves, self.modes).real
        return self.restore(round(phase*len(self.poses)) % len(self.poses), xyz)

    def restore(self, index, xyz):
        nearest = self.poses[index]
        j = {k: v.copy() if isinstance(v, np.ndarray) else v for k, v in nearest.items()}
        j.update(zip(self.names, xyz))
        for k in ('face', 'axis', 'normal', 'shN'):
            if k in j:
                j[k] = _unit(j[k])
        for a, b in [('axis', 'cross'), ('normal', 'vertical')]:
            if a in j and b in j:
                j[b] = _unit(j[b] - j[a]*(j[a] @ j[b]))
        for (a, b), length in self.lengths.items():
            j[b] = j[a] + length*_unit(j[b]-j[a])
        if 'bowU' in j and j['bowF'][0]:
            # Merry Man bow, 46 units between tips and 6 units of brace height.
            grip = j['bowG']
            axis = _unit(j['bowU']-j['bowD'])
            brace = j['bowK']-grip
            j['bowK'] = grip + 6*_unit(brace-axis*(brace @ axis))
            j['bowU'], j['bowD'] = j['bowK']+23*axis, j['bowK']-23*axis
        return j


def bind_walk(raw_joints, byid):
    return bind_indices(raw_joints, walk_indices(byid))


def bind_indices(raw_joints, indices):
    """Cache the fitted walk only for the currently loaded pose archive."""
    source = walk = None
    count = sum(k.startswith('6_') for k in indices)

    timeline = [indices[f'6_{i}'] for i in range(count)]

    def cycle(z):
        nonlocal source, walk
        if z is not source:
            walk = _Walk([raw_joints(z, f'6_{i}') for i in range(count)], timeline)
            source = z
        return walk

    @wraps(raw_joints)
    def joints(z, key):
        return cycle(z).game_pose(indices[key]) if key in indices else raw_joints(z, key)

    joints.sample = lambda z, phase: cycle(z).sample(phase)
    return joints
