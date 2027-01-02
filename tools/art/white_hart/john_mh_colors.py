"""Little John's sun-warmed complexion, pine wool and copper hair."""
import numpy as np
from woodsman_colors import C, KIND, palette, shade

palette('portrait complexion','682436','df8050','ffe2a7')
palette('root beard','321123','852c19','e86c24')
palette('russet','521922','b23e13','ff9d35')
palette('copper','7f251a','d55b1e','ffc45b')
palette('brow','37101a','732312','b64a1a')
palette('iris','102432','32645e','97be94')
palette('sclera ivory','af795d','f1c68e','fff4d3')
palette('smile','311222','67202b','9c412a')
KIND.update(portrait='portrait',root='hair',beard='hair',russet='hair',copper='hair',
            iris='print',ivory='print',brow='print',smile='print')


def surface(tone,light,reflection,normal,uv,kind,noise):
    mask=kind=='portrait'
    x,y,z=uv[mask].T
    cheek=np.exp(-((abs(x)-1.56)/.93)**2-((z+.98)/.52)**2)
    tone[mask]=.21+.70*light[mask]+.07*reflection[mask]**10-.085*cheek
    return tone
