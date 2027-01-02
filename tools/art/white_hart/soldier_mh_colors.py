"""North Star livery and the sun-browned face below the helmet."""
import numpy as np
from watch_colors import C, KIND, palette, shade, surface as armour

palette('portrait','692338','dd8050','ffe6ac')
palette('mouth','551829','a54531','f38852')
palette('sclera','9d6046','e8b784','fff1cc')
palette('iris','221624','7c4023','d4924d')
palette('pupil brow','120d1b','2c171a','65311e')
palette('whisker','25111d','64301c','ac5625')
KIND.update(portrait='face',mouth='print',sclera='print',iris='print',
            pupil='print',brow='print',whisker='hair')


def surface(tone,light,reflection,normal,uv,kind,noise):
    tone=armour(tone,light,reflection,normal,uv,kind,noise)
    mask=kind=='face'
    x,y,z=uv[mask].T
    cheek=np.exp(-((abs(x)-1.61)/.91)**2-((z+1.03)/.5)**2)
    tone[mask]=.21+.69*light[mask]+.063*reflection[mask]**10-.08*cheek
    return tone
