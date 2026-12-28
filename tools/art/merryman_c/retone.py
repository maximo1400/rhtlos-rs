import numpy as np
from pathlib import Path
from colors import C
D=Path(__file__).parent
t=dict(np.load(D/'v1/tones.npz'));q=np.load(D/'tones_cal.npz')
for n,w in dict(mantle=.6,hood=.76,rim=.91,collar=1,edge=.65,tab=.47,band=1,wood=.26,belt=.92,shoe=.16).items():
 p=np.array(C[n])
 if n=='mantle':p=np.array([[9,22,2],[37,69,3],[63,122,8],[111,174,12],[160,201,13]])
 c=np.array([np.interp(np.arange(33),np.linspace(0,32,len(p)),a) for a in p.T]).T
 t[n+'_k']=q[n+'_k'];t[n+'_c']=c*w+q[n+'_c']*(1-w)
np.savez(D/'tones.npz',**t)
