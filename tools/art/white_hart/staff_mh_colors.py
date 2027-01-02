"""Oak wool, dark chestnut beard and a windswept complexion."""
import numpy as np
from staff_colors import C, KIND, palette, shade

palette('portrait throat','662337','d57844','ffdda0')
palette('iris','29202a','774123','d7994f')
palette('sclera','9d6550','ebc28e','ffefd6')
palette('mouth','48202a','8c3725','ed8c58')
palette('whisker','352027','795343','bba47c')
KIND.update(portrait='face',iris='print',sclera='print',mouth='print',brow='print')


def surface(tone,light,reflection,normal,uv,kind,noise):
    mask=kind=='face'
    x,y,z=uv[mask].T
    cheek=np.exp(-((abs(x)-1.6)/.84)**2-((z+.91)/.58)**2)
    beard=np.clip((-z-2.05+.47*abs(x))/.59,0,1)*np.clip(y-.4,0,1)
    tone[mask]=.2+.73*light[mask]+.06*reflection[mask]**11-.08*cheek-.21*beard
    return tone
