"""Weld yellow, auburn curls and weathered skin."""
import numpy as np
from outlaw_colors import C, KIND, palette, shade

palette('portrait throat','622336','dc7f4b','ffe1a4')
palette('iris','19202b','457670','a2c292')
palette('sclera','965342','f4c88d','fff1cb')
palette('root beard','301326','812b17','de6220')
palette('copper','521927','b44516','ffa439')
palette('smile','572133','8e3628','c4653d')
KIND.update(portrait='face',iris='print',sclera='print',root='hair',beard='hair',
            copper='hair',smile='print',brow='print')


def surface(tone,light,reflection,normal,uv,kind,noise):
    mask=kind=='face'
    x,y,z=uv[mask].T
    cheek=np.exp(-((abs(x)-1.59)/.79)**2-((z+.93)/.48)**2)
    tone[mask]=.20+.72*light[mask]+.058*reflection[mask]**11-.075*cheek
    return tone
