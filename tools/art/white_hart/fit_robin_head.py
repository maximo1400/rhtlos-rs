"""Bake Robin’s head from MakeHuman HM08 core data (CC0).

Run from a scratch directory containing the files below, using their
basenames. Copy robin_head.npz into white_hart after review.
Source https://github.com/makehumancommunity/makehuman/tree/a8bc2d54ff0ac92e78ff71431b1023eda42bf482/makehuman/data
  3dobjs/base.obj
  targets/macrodetails/caucasian-male-{young,old}.target
  targets/chin/chin-{width,prominent}-incr.target
  targets/head/head-{rectangular,fat-decr,age-incr}.target
"""
import numpy as np
from hm08 import head_mesh

q,faces=head_mesh([
    ('caucasian-male-young',.94),
    ('caucasian-male-old',.06),
    ('chin-prominent-incr',.46),
    ('chin-width-incr',.23),
    ('head-rectangular',.08),
    ('head-fat-decr',.17),
    ('head-age-incr',0)
], subdivisions=2)

# Model coordinates for the White Hart rig.
q=(q-[0,.59,8.22])*[3.91,3.49,3.76]
x,y,h=q.T.copy()
def gauss(x,w):
    return np.exp(-(x/w)**2)
smile=gauss(h+2.72,.58)*gauss(abs(x)-1.14,.74)*np.clip(y-1.48,0,1)
q[:,2]+=(.34+.12*np.sign(x))*smile
q[:,0]+=.23*np.sign(x)*smile
q[:,1]-=.06*smile
# Lift the cheeks and shape a firm jaw beneath them.
q[:,1]+=.12*gauss(h+1.12,.5)*gauss(abs(x)-1.59,.64)*np.clip(y-1,0,1)
q[:,0]+=.24*np.sign(x)*gauss(h+3.58,.96)*gauss(abs(x)-1.65,.87)
q[:,1]+=.15*gauss(h+3.85,.52)*np.clip(y-1.52,0,1)
q[:,2]+=.10*gauss(h+3.9,1.1)
# Curls cover the nape, and the crown stays under the cap.
q[:,2]-=.18*np.maximum(0,h-1.45)
# Taper the neck into the throat and bring the ears out of the curls.
neck=np.clip((-h-2.26)/2.38,0,1)*np.clip((2.1-y)/1.32,0,1)
q[:,0]*=1-.33*neck
q[:,1]+=(-.44-y)*.44*neck
q[:,2]+=.27*neck
ear=np.clip((abs(x)-2.58)/.46,0,1)*gauss(h+.48,1.58)
q[:,1]+=.63*ear
q[:,0]+=.095*np.sign(x)*ear
np.savez_compressed('robin_head.npz',points=q.astype('f'),faces=faces.astype('i'))
