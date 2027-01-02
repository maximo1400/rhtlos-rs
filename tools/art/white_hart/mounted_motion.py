"""Knight02 action curves. A shared bank image always uses one canonical pose."""
from dataclasses import dataclass
from math import sin, cos, pi, tau
import numpy as np
from scipy.spatial.transform import Rotation


@dataclass
class Pose:
    t: float = 0
    walk: float = 0
    gallop: bool = False
    turn: float = 0
    rear: float = 0
    lean: float = 0
    swing: float = 0
    fall: float = 0
    nod: float = 0
    duck: float = 0

    def place(self, m, weapon):
        if not (self.turn or self.rear or self.fall):
            return
        points = np.asarray(m.v)
        if self.rear:
            # Keep the hind hooves grounded as the horse lifts its forelegs.
            pivot = np.array([0,-18,0])
            rot = Rotation.from_rotvec([.51*self.rear,0,0])
            points = rot.apply(points-pivot)+pivot
            points[:,1] += 15*self.rear
            points[:,2] = np.maximum(points[:,2],0)
        if self.fall:
            # The rider rolls out of the saddle onto the near side.
            f = self.fall
            part = points[weapon:]
            pivot = np.array([0, -2, 49])
            part[:] = Rotation.from_rotvec([1.5*f,0,0]).apply(part-pivot)+pivot
            part[:,0] += 18*sin(f*pi/2)
            part[:,2] -= f*38+5*sin(pi*f)
            part[:,2] = np.maximum(part[:,2],.4)
        m.v = Rotation.from_rotvec([0,0,self.turn]).apply(points)


def action(a,k,n):
    u = k/max(n-1,1)
    wave = sin(pi*u)
    pose = Pose()
    if a in (6,143,10,156,55):
        pose.gallop = a in (10,156)
        pose.walk = 1
        pose.t = tau*k/n
        if a == 55:
            pose.turn = pi/4
        if pose.gallop:
            pose.lean = .36
            if a == 156:
                pose.swing = wave
    elif a in (5,8,51,12,144):
        pose.walk = (1-u if a == 12 else .5)
        pose.t = tau*(u-.5)
    elif a in (41,105,47):
        pose.fall = 1 if a == 47 else np.clip((k-7)/9,0,1)
        pose.rear = 0 if a == 47 else sin(pi*min(k/9,1))**2
        pose.turn = pi/4*(1-min(k/9,1)) if a == 105 else 0
        pose.nod = .04+.80*wave if a == 47 else 0
        pose.lean = .65*sin(pi*pose.fall)
    elif a in (44,49,40,141,142,166):
        pose.rear = wave**2*(.89 if a == 142 else .19)
        pose.lean = -wave*.46 if a != 166 else wave*.84
        pose.nod = -.3*wave
    elif a == 52 or 54 <= a <= 110:
        pose.turn = pi/4
        # Crouch over the pommel in guard and follow the flail through contact.
        pose.lean = .29
        if a == 52:
            pose.lean *= u
            pose.turn *= u
            pose.rear = .54*wave**2
        elif 59 <= a <= 70 or a == 101:
            pose.swing = wave**2
            pose.lean += wave*.27
        elif a == 75:
            pose.rear = wave**2
            pose.swing = wave
        elif a in (71,76,79,107,110):
            pose.lean = .32 + (.4 if a == 79 else -.09)*wave
            pose.rear = .07*wave
            pose.duck = 1.2*wave if a == 71 else 0
        else:
            pose.lean += .37*wave
            pose.duck = u if a == 102 else 0
            pose.nod = .32*wave
    else:
        pose.nod = wave*(1 if a in (1,140) else .42)
        pose.lean = .05*wave
    return pose
