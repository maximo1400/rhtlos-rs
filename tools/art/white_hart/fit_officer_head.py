"""Bake the officer head from MakeHuman HM08 core data (CC0).

Run from a scratch directory containing the files below, using their
basenames. Copy officer_head.npz into white_hart after review.
Source https://github.com/makehumancommunity/makehuman/tree/a8bc2d54ff0ac92e78ff71431b1023eda42bf482/makehuman/data
  3dobjs/base.obj
  targets/macrodetails/caucasian-male-{young,old}.target
  targets/chin/chin-{width,prominent}-incr.target
  targets/head/head-{rectangular,fat-decr,age-incr}.target
"""
import numpy as np
from hm08 import head_mesh

q,faces=head_mesh([
    ('caucasian-male-young',.47),
    ('caucasian-male-old',.53),
    ('chin-prominent-incr',.46),
    ('chin-width-incr',.38),
    ('head-rectangular',.25),
    ('head-fat-decr',.24),
    ('head-age-incr',.18)
], subdivisions=1)

# Square the jaw below the cheeks without moving the mouth or ears.
def ease(x):
    t=np.clip(x,0,1)
    return t*t*(3-2*t)
x,y,h=q.T.copy()
side=ease((abs(x)-.095)/.48)
angle=side*ease((y-.18)/.49)*ease((1.49-y)/.44)*ease((7.72-h)/.63)*ease((h-6.53)/.48)
chin=ease((y-1.05)/.39)*ease((7.27-h)/.26)
q[:,0]+=np.sign(x)*(.103*angle+.058*chin*ease(abs(x)/.24))
q[:,1]+=.081*chin
q[:,2]-=.092*angle+.019*chin
np.savez_compressed('officer_head.npz',points=q.astype('f'),faces=faces.astype('i'))
