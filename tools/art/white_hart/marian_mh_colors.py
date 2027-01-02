"""Marian's blue and gold concept palette."""
import numpy as np
from velvet_colors import C, KIND, palette, shade

palette('cloak hood','0c1028','222d70','4865c3')
palette('gown','101230','283c91','5677d4')
palette('inside slit','100e20','1b1c4b','393263')
palette('lining','30152e','922942','dd6640')
palette('portrait','672038','dc7950','ffdfa0')
palette('iris','241629','684127','d68b40')
palette('mouth','ae5048','d96457','fc9978')
palette('lash','110d19','291321','652d2c')
palette('wave','201123','452337','96513f')
KIND.update(portrait='face',mouth='print',iris='print',lash='print',wave='hair')


def surface(tone,light,reflection,normal,uv,kind,noise):
    mask=kind=='face'
    x,y,z=uv[mask].T
    cheek=np.exp(-((abs(x)-1.48)/.68)**2-((z+.84)/.43)**2)
    tone[mask]=.28+.64*light[mask]+.063*reflection[mask]**12-.055*cheek
    return tone
