import numpy as np
from pathlib import Path
D=Path(__file__).parent
p=dict(np.load(D/'tones_cal.npz'))
def ramp(*h):
 x=np.array([list(bytes.fromhex(q)) for q in h],float);return np.stack([np.interp(np.linspace(0,len(x)-1,33),np.arange(len(x)),a) for a in x.T],1)
x=np.linspace(0,1,33)[:,None]
for n,k in dict(hood=1.0,mantle=1.06,tab=1.12,case=.8,shoe=.92).items():p[n+'_c']=p[n+'_c']*k*(.62+.5*x)*[1.05,1,.85]
p['belt_c']=p['belt_c']*.6
p['hose_c']=ramp('040300','14190a','28381a','44592c','66803f','86985a')
p['sleeve_c']=ramp('020200','08140a','133a18','20562a','417e46')
p['skin_c']=ramp('180a00','64401a','b07c42','e8c08a','fcecc8')
p['hand_c']=ramp('180a00','6a4418','b88644','ecc88c','fdf2d0')
p['feather_c']=ramp('6a5638','c4aa80','f0e0c0','ffffff')
np.savez(D/'tones.npz',**p)
