"""Bronzed mail, indigo broadcloth and gilt bindings."""
import numpy as np
from hart_colors import C,KIND,palette,shade
from north_star import surface as base_surface


palette('eye lip brow','160e1a','3b1714','79462f')
palette('skirt mail','120f1b','685850','f1d3a3')
palette('hem sleeve cuff collar scab','0b0b22','1a2a5c','526ca3')
palette('guard brass star','713416','eb9934','fff0a0')
palette('belt shaft grip boot glove inside','140c18','502b1e','ae6740')
palette('blade plate knee greave','161326','70686a','ffe5bf')
KIND.update(skirt='weave',mail='weave',greave='metal',knee='metal',plate='metal',
            brass='metal',blade='blade',glove='leather',star='print',guard='metal')


def surface(tone,light,reflection,normal,uv,kind,noise):
    value=base_surface(tone,light,reflection,normal,uv,kind,noise)
    mask=kind=='weave'
    u,_,v=uv[mask].T
    glow=np.zeros_like(v)
    for row in (np.floor(v),np.floor(v)+1):
        dx=(u+.5*row+.5)%1-.5
        dy=(v-row)*.72
        wire=np.clip(1.35-7.5*abs(np.hypot(dx+.14*dy,dy)-.35),0,1)
        glow=np.maximum(glow,wire*np.clip(.62+.74*dy-.46*dx,0,1))
    value[mask]=.09+.21*light[mask]+glow*(.36+.28*light[mask])
    skin=kind=='complexion'
    value[skin]=.16+.71*light[skin]+.035*reflection[skin]**8+.033*noise(uv[skin]*2.2)
    return value

palette('skin nose','491f17','b4673d','ffda91')
palette('ear','431815','a35133','eaad6e')
palette('crease','31151a','713420','b77445')
palette('lid','42201a','bd8862','f2c994')
KIND.update(skin='complexion',nose='complexion',lid='print',eye='print',brow='print',lip='print',ear='print')
