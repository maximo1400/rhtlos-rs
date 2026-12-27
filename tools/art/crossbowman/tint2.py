import numpy as np
from pathlib import Path
D=Path(__file__).parent
p=dict(np.load(D/'tones.npz'))
def ramp(*h):
 x=np.array([list(bytes.fromhex(q)) for q in h],float);return np.stack([np.interp(np.linspace(0,len(x)-1,33),np.arange(len(x)),a) for a in x.T],1)
p['belt_c']=ramp('050404','181210','2c2320','40352e')
p['shoe_c']=ramp('020204','14121a','241f2a','37303c')
p['leg_c']=ramp('0b0c0d','3e4344','7a878d','b2c3cc','eaf3f8')
p['mail_c']=ramp('0d0d0c','4a4b4a','8a8f8f','c2cacb','f4f8fa')
p['trim_c']=ramp('10181f','2f4c5d','567f98','96bfd6')
p['skin_c']=ramp('0c0705','4a2a16','8a5228','c08448')
p['mantle_c']=ramp('0f0d0a','544d40','8e8670','b9b094','e6dfca')
p['hood_c']=ramp('0b0a08','464136','827b67','ada48a','d6cfb8')
p['helm_c']=ramp('2a2824','827e74','aeaaa0','cccac2','f2f1ec')
p['hood_c']=ramp('100e0b','5c5546','9a917c','c2b89c','e2dbc4')
p['chain_c']=np.minimum(255,p['chain_c'])*[1.02,.98,.93];p['hauberk_c']=p['hauberk_c']*[1.02,.97,.92]
np.savez(D/'tones.npz',**p)
