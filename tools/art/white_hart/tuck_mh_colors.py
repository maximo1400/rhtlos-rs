"""Warm skin, flushed cheeks and chestnut hair for the White Hart habit."""
import numpy as np
from habit_colors import C, KIND, palette, shade

palette('portrait throat','762836','e68a52','ffe3a1')
palette('throat','612834','c46a42','f9ae70')
palette('iris','33171e','7d431c','deb05a')
palette('sclera','a96453','f1c898','fff3cf')
palette('mouth','853637','c4563a','fa9770')
KIND.update(portrait='face',iris='print',sclera='print',mouth='print',brow='print')


def surface(tone,light,reflection,normal,uv,kind,noise):
    mask=kind=='face'
    x,y,z=uv[mask].T
    flush=np.exp(-((abs(x)-1.91)/.93)**2-((z+.97)/.63)**2)*np.clip(y-1,0,1)
    tone[mask]=.22+.69*light[mask]+.08*reflection[mask]**11-.112*flush
    return tone
