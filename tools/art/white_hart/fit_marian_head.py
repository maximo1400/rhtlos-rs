"""Marian's CC0 MakeHuman HM08 head. Use the same source revision as
fit_robin_head.py with base.obj and the target files named below from
macrodetails, chin and head. Run from the directory containing those files.
"""
import numpy as np
from hm08 import head_mesh

weights=[('caucasian-female-young',.93),('caucasian-female-old',.07),
         ('chin-width-decr',.15),('chin-prominent-incr',.19),('head-oval',.16)]
q,faces=head_mesh(weights,subdivisions=2,height_offset=1.38)
q=(q-[0,.422,8.194])*[3.72,3.32,3.49]
x,y,z=q.T.copy()
neck=np.clip((-z-1.78)/1.8,0,1)*np.clip((2.2-y)/1.38,0,1)
q[:,0]*=1-.46*neck
q[:,1]+=(-.24-y)*.62*neck
q[:,2]+=.88*neck
q[:,2]+=.10*np.exp(-((np.abs(x)-.85)/.49)**2-((z+2.05)/.34)**2)*np.clip(y-2,0,1)
np.savez_compressed('marian_head.npz',points=q.astype('f'),faces=faces.astype('i'))
