"""The stockier crossbow guard with a broad jaw and dark moustache."""
from functools import partial
import numpy as np
from ranged import Heavy, build as rig, joints as fitted_joints, unit, lerp, frame_drop
from archer_mh_face import FittedFace, face

allow_margin=True


class Guard(FittedFace, Heavy):
    pass


def joints(z,key):
    j=fitted_joints(z,key)
    if 87 <= int(key.split('_')[0]) <= 94 and j['state'][2]:
        # Sight along the stock at full draw without looking straight
        # down as the prod is braced for reloading.
        weight=min(1., max(0., (j['axis'][2]+.75)/.45))
        j['face']=unit(lerp(j['face'],j['axis'],weight))
    return j


def build(j):
    if j['state'][2]:
        # The forearm supports the tiller from below. Fade out as the
        # weapon turns vertical so both hands can span the string.
        axis, side = j['axis'], j['cross']
        top = unit(np.cross(side,axis))
        weight = np.clip((top[2]-.38)/.42,0.,1.)
        j = j.copy()
        for name,limit in [('elL',-4.2), ('wrL',-2.65), ('haL',-1.18),
                           ('wrR',-1.95), ('haR',-1.05)]:
            height = (j[name]-j['origin']) @ top
            j[name] = j[name] - weight*max(0.,height-limit)*top
    return rig(j,Guard,partial(face,heavy=True))


figure=build
