import numpy as np
from pathlib import Path
D=Path(__file__).parent
p=dict(np.load(D/'tones_cal.npz'))
def ramp(*h):
 x=np.array([list(bytes.fromhex(q)) for q in h],float);return np.stack([np.interp(np.linspace(0,len(x)-1,33),np.arange(len(x)),a) for a in x.T],1)
p['tunic_c']=ramp('040300','121203','20260d','2f3d1a','47592f','6e7a48')
p['sleeve_c']=ramp('040300','101002','1e220c','2e3a1b','4a5832')
p['hose_c']=ramp('030200','100f02','1f220a','323517','4e5230')
p['mantle_c']=ramp('0c0400','341702','582c04','78400c','98602a')
p['hair_c']=ramp('1a1006','443018','70583a','967e60','baa484')
np.savez(D/'tones.npz',**p)
