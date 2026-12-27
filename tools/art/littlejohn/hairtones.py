"""hairtones.py : after paint.py calibrate: where his face, only a few pixels wide, has mixed into the tones of hair, beard and fringe, colours.py is taken instead"""
import numpy as np;from pathlib import Path;from colors import C
p=Path(__file__).parent/'tones.npz';z=dict(np.load(p));x=np.linspace(0,1,33)[:,None]
for n in ('hair','beard','fringe','brow'):
    if n+'_c' in z: a,b,c=(np.array(v,float) for v in C[n]);z[n+'_c']=a+np.minimum(2*x,1)*(b-a)+np.maximum(2*x-1,0)*(c-b)
np.savez(p,**z)
