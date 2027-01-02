"""Lean North Star lancer beneath the broad kettle hat."""
import numpy as np
from lancer import Lancer, build as rig, joints as fitted_joints, unit
from guard_portrait import OpenCoif

allow_margin=True


class LanceGuard(OpenCoif,Lancer):
    pass


def joints(z, key):
    j = fitted_joints(z, key)
    j['shoulder_carry'] = key.startswith(('5_', '6_', '8_'))
    return j


def shoulder_carry(j):
    # Place the shaft outside the brim, then solve the arm to its grip.
    j = j.copy()
    shoulder = j['shL']
    axis = unit(j['bow2'] - j['bow0'])
    rest = shoulder + np.array([-1.35, .35, 3.25])
    j['bow0'] = rest - 39 * axis
    j['bow2'] = rest + 26 * axis
    hand = rest - 10 * axis
    reach = unit(hand - shoulder)
    bend = np.array([-.65, 0., -1.])
    bend = unit(bend - reach * (bend @ reach))
    length = np.linalg.norm(hand - shoulder)
    along = (length**2 + 8.5**2 - 10.5**2) / (2 * length)
    elbow = shoulder + along * reach + np.sqrt(max(0., 8.5**2 - along**2)) * bend
    j['elL'] = elbow
    j['wrL'] = hand + 2.35 * unit(elbow - hand)
    j['haL'] = hand
    return j


def build(j):
    if j.get('shoulder_carry'):
        j = shoulder_carry(j)
    m=rig(j,LanceGuard)
    at,axes=m.face
    m.portrait(at(0,.42,.02),*axes,(.76,.86,.84))
    return m


figure=build
