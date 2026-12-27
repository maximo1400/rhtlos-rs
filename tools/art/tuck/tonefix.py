"""tonefix.py : after paint.py calibrate. Where the outline is a little off, brown cloth gets into the light materials' colours: their darkest part is left out."""
import numpy as np
from pathlib import Path
f=Path(__file__).parent/'tones.npz';z=dict(np.load(f));q=np.linspace(0,1,33)
for n,a in dict(skin=.3,hand=.2,toe=.42,rope=.25,cross=.3,wood=.2,lining=.25).items():
    if n+'_c' in z: z[n+'_c']=np.stack([np.interp(a+(1-a)*q,q,z[n+'_c'][:,j]) for j in range(3)],1)
np.savez(f,**z)
# the cloth a little darker and warmer, as measured (meancol.py)
z=dict(np.load(f))
for n in ('robe','panel','habit','mantle','hood','sleeve','cuff'):
    c=np.stack([np.interp(q**1.17,q,z[n+'_c'][:,j]) for j in range(3)],1);z[n+'_c']=c*[1.,.965,.82]
np.savez(f,**z)

# his monk's cut: calibration mixes the ring of hair with the skin beside it; these are the browns of the ring itself
import numpy as _n;from pathlib import Path as _P
_f=_P(__file__).with_name('tones.npz');_a=dict(_n.load(_f));_x=_n.linspace(0,1,33);_a['hair_c']=_n.stack([_n.interp(_x,[0,.3,.6,1],c) for c in([24,74,112,156],[6,34,60,96],[0,5,14,36])],1).astype(_a['hair_c'].dtype);_n.savez(_f,**_a)
