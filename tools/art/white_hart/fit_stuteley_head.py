"""Fit Stuteley's CC0 HM08 head from the data revision in fit_robin_head.py.
Run beside base.obj and the male macrodetails, chin and head targets below.
"""
import numpy as np
from hm08 import head_mesh

weights=[('caucasian-male-young',.51),('caucasian-male-old',.49),
         ('chin-width-incr',.12),('head-age-incr',.35)]
q,faces=head_mesh(weights,subdivisions=2)
q=(q-[0,.59,8.22])*[3.94,3.64,3.91]
q[:,2]+=.8
x,y,z=q.T.copy()
front=np.clip(y-1,0,1)
# High cheeks, a lean jaw and one slightly raised corner of the mouth.
q[:,1]+=.18*np.exp(-((abs(x)-1.55)/.67)**2-((z+.93)/.52)**2)*front
q[:,1]-=.12*np.exp(-((abs(x)-1.81)/.61)**2-((z+1.96)/.48)**2)*front
q[:,2]+=(.19+.09*np.sign(x))*np.exp(-((abs(x)-1.11)/.66)**2-((z+2.6)/.58)**2)*front
neck=np.clip((-z-2.15)/2.18,0,1)*np.clip((2.12-y)/1.47,0,1)
q[:,0]*=1-.32*neck
q[:,1]+=(-.37-y)*.49*neck
q[:,2]+=.44*neck
np.savez_compressed('stuteley_head.npz',points=q.astype('f'),faces=faces.astype('i'))
