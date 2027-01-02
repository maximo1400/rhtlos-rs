"""Skin and eye detail for the two polearm guards."""
import numpy as np
from armour_colors import C, KIND, palette, shade, surface as armour

palette('portrait','692338','dd8050','ffe6ac')
palette('mouth','551829','a54531','f38852')
palette('sclera','9d6046','e8b784','fff1cc')
palette('iris','221624','7c4023','d4924d')
palette('pupil arch','120d1b','2c171a','65311e')
KIND.update(portrait='face',mouth='print',sclera='print',iris='print',pupil='print',arch='print')


def surface(tone,light,reflection,normal,uv,kind,noise):
    tone=armour(tone,light,reflection,normal,uv,kind,noise)
    mask=kind=='face'
    x,y,z=uv[mask].T
    cheek=np.exp(-((abs(x)-1.61)/.91)**2-((z+1.03)/.5)**2)
    tone[mask]=.21+.69*light[mask]+.063*reflection[mask]**10-.08*cheek
    mail=kind=='rings'
    x,y,z=uv[mail].T
    # Both coifs use the loft coordinates (ring radius, angle, distance).
    u=np.arctan2(y,x)*18/(2*np.pi)
    v=z/.72
    wire=np.zeros_like(v)
    for row in (np.floor(v),np.floor(v)+1):
        dx=(u+.5*row+.5)%1-.5
        dy=(v-row)*.72
        d=np.hypot(dx+.15*dy,dy)
        wire=np.maximum(wire,np.clip(1.4-7*abs(d-.35),0,1)*np.clip(.58+.75*dy-.38*dx,0,1))
    tone[mail]=.065+.18*light[mail]+wire*(.45+.37*light[mail])
    return tone
