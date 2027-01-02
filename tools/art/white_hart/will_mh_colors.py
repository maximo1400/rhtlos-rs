"""Scarlet wool, warm copper curls and freckled skin."""
import numpy as np
from scarlet_colors import C, KIND, palette, shade

palette('portrait', '652633','e99362','ffe6b1')
palette('iris','112134','396073','91bbba')
palette('root','2b111d','84301b','ed803b')
palette('curl','4a1820','c9511a','ffc35b')
palette('brow','38131d','73271b','ab5426')
palette('lipline','4d1920','892a2b','b04428')
palette('iron','111323','545565','c9d3d5')
KIND.update(portrait='portrait',iris='print',root='hair',curl='hair',brow='print',
            lipline='print',iron='metal')


def surface(tone,light,reflection,normal,uv,kind,noise):
    mask=kind=='portrait'
    x,y,z=uv[mask].T
    cheek=np.exp(-((abs(x)-1.4)/1.12)**2-((z+.97)/.44)**2)*np.clip(y-1,0,1)
    freckles=np.clip((noise(uv[mask]*7.3)-.34)*4,0,1)
    tone[mask]=.18+.72*light[mask]+.05*reflection[mask]**10-cheek*(.05+.17*freckles)
    return tone
palette('sclera','99664e','f4ca90','fff2d3')
