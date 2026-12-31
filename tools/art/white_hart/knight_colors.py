"""North Star foot knight in indigo wool and burnished iron."""
from hart_colors import C, KIND, palette, shade
import numpy as np
from north_star import surface as base_surface

palette('coat','090d22','1d2c5a','566ca5')
palette('bib mail collar','0c0e1b','625956','eed6ac')
palette('helm hand leg paul vamb boot','131324','79706a','ffedc8')
palette('guard brass hem','6b2b12','db8825','ffdc89')
palette('star','9d4f16','ffce66','fff5b5')
palette('blade','292742','9595a1','fff6db')
palette('belt grip scab','180e1d','633420','bb763f')
palette('visor','050511','0d0a12','170f17')
KIND.update(bib='links',mail='links',collar='collar',hand='metal',leg='metal',paul='metal',
            vamb='metal',boot='metal',guard='metal',brass='metal',helm='metal',
            star='print',blade='blade',visor='flat',scab='leather',grip='leather')


def surface(tone, light, reflection, normal, uv, kind, noise):
    value = base_surface(tone, light, reflection, normal, uv, kind, noise)
    # Interpolate a circular coordinate across the seam, then stagger the rows.
    for name, count, pitch in [('links', 10, 1.05), ('collar', 26, .94)]:
        mask = kind == name
        x,y,h = uv[mask].T
        u = np.arctan2(y,x)*count/(2*np.pi)
        v = h/pitch
        glow = np.zeros_like(v)
        for row in [np.floor(v),np.floor(v)+1]:
            dx = (u+.5*row+.5)%1-.5
            dy = (v-row)*.72
            radius = np.hypot(dx+.14*dy,dy)
            wire = np.clip(1.35-7.5*abs(radius-.35),0,1)
            glow = np.maximum(glow,wire*np.clip(.62+.74*dy-.46*dx,0,1))
        value[mask] = .07+.16*light[mask]+glow*(.39+.33*light[mask])
    return value
