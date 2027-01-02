"""Warm skin and green irises for the MakeHuman variant."""
import numpy as np
from hart_colors import C, KIND, palette, shade

palette('portrait','562029','d67a43','ffe3a0')
palette('iris','13202a','256052','87b667')
KIND.update(portrait='human',iris='print')

palette('stubble','562432','b66b47','edc48b')
palette('beard','21131d','593128','af6334')
KIND.update(stubble='stubble',beard='beard')

def surface(tone,light,reflection,normal,uv,kind,noise):
    mask=kind=='human'
    x,y,z=uv[mask].T
    shadow=np.clip((z+.48)*.19,0,.19)*np.clip(y-1,0,1)
    tone[mask]=.23+.67*light[mask]+.065*reflection[mask]**12-shadow
    for name,scale in [('stubble',15.),('beard',5.)]:
        mask=kind==name
        if not mask.any():
            continue
        p=uv[mask].copy()
        p[:,0]*=1-.09*p[:,2]
        grain=noise(p*[scale,scale,scale*(.95 if name=='stubble' else .39)])
        tone[mask]=.21+.65*light[mask]+.14*grain
    return tone
