"""The slim longbow guard with a fitted face under the oval cap."""
import numpy as np
from ranged import Archer, build as rig, joints as fitted_joints, unit
from archer_mh_face import FittedFace, face

allow_margin=True


class Bowman(FittedFace, Archer):
    pass


def joints(z,key):
    j=fitted_joints(z,key)
    # Keep the helmet over the collar through idle, walk and run transitions.
    # Work in the torso frame so a lean still carries the head with it.
    if int(key.split('_')[0]) in (0, 3, 5, 6, 7, 8, 9, 10, 11):
        shoulders = (j['shL'] + j['shR']) * .5
        up = unit(shoulders - (j['hiL'] + j['hiR']) * .5)
        forward = unit(np.cross(up, j['shR'] - j['shL']))
        depth = (j['head'] - shoulders) @ forward
        j['head'] = j['head'] - forward * max(0., depth - .82) * .9
    if 87 <= int(key.split('_')[0]) <= 94:
        j['face']=unit(j['arrT']-j['bowK'])
    if key == '87_3':
        # The drawing hand is still bringing the arrow to the string.
        # Leave the bow unbent and carry the shaft with the hand for this pose.
        j['loose_arrow'] = j['arrT'] - j['bowK']
        j['bowF'][1] = 0
    return j


def build(j):
    m = rig(j,Bowman,face)
    if 'loose_arrow' in j:
        shaft = j['loose_arrow']
        axis = unit(shaft)
        nock = j['haR'] - 2*axis
        tip = nock + shaft
        m.line = .045
        m.tube('wood', [nock,tip], .29, 6)
        m.tube('feather', [nock+axis,nock+4*axis], [.66,.28], 6)
        m.tube('helm', [tip-1.8*axis,tip], [.66,.06], 5)
    return m


figure=build
