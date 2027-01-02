"""Bake Tuck's HM08 head using the CC0 data revision in fit_robin_head.py.
Run beside base.obj, the male macrodetails, chin and head targets below.
"""
import numpy as np
from hm08 import head_mesh

weights=[('caucasian-male-young',.51),('caucasian-male-old',.49),
         ('chin-width-incr',.36),('head-fat-incr',.69),('head-age-incr',.2)]
q,faces=head_mesh(weights,subdivisions=2)
q=(q-[0,.59,8.22])*[4.27,3.65,3.55]
q[:,2]+=.73
x,y,z=q.T.copy()
front=np.clip(y-1,0,1)
jowl=np.exp(-((z+2.57)/1.32)**2)
q[:,0]*=1+.047*jowl
q[:,1]+=.25*jowl*front
q[:,1]+=.18*np.exp(-((abs(x)-1.72)/.78)**2-((z+1.13)/.79)**2)*front
q[:,2]+=.31*np.exp(-((abs(x)-1.11)/.66)**2-((z+2.49)/.61)**2)*front
neck=np.clip((-z-2.15)/2.18,0,1)*np.clip((2.12-y)/1.47,0,1)
q[:,0]*=1-.26*neck
q[:,1]+=(-.37-y)*.49*neck
q[:,2]+=.44*neck
# Blend the base of the skull into the back of the collar.
nape=np.clip((-y-1.32)/1.85,0,1)*np.clip((-z-.59)/1.63,0,1)
q[:,1]+=.29*nape
np.savez_compressed('tuck_head.npz',points=q.astype('f'),faces=faces.astype('i'))
