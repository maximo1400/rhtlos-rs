import numpy as np
from pathlib import Path
D=Path(__file__).parent
p=dict(np.load(D/'tones_cal.npz'))
p['belt_c']=np.linspace([4,3,0],[84,58,30],33)
if 'rich' in D.name:p['hair_c']=np.linspace([8,5,3],[104,80,62],33);p['cuff_c']=p['band_c']*.92
if 'friend' in D.name:p['hair_c']=np.linspace([22,12,3],[176,122,62],33);p['cuff_c']=p['band_c']*.9
np.savez(D/'tones.npz',**p)
