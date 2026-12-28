"""tones.npz: the first calibration, the shield's own colours, hood and mantle from the last calibration with a brighter orange"""
import os
import numpy as np;from PIL import Image;from pathlib import Path
os.chdir(Path(__file__).parent)
q=np.array(Image.open('gear1.png'),float)
Y,X=np.indices(q.shape[:2])
p=dict(np.load('first/tones.npz'))
sample=np.concatenate([q[((X-x)/7)**2+((Y-y)/6)**2<1] for x,y in [(281,47),(358,47),(427,207),(505,206),(583,138)]])
sample=sample[sample[:,0]!=120]
for name,s in [('panel',sample[sample[:,0]-sample[:,1]<25]),('ochre',sample[sample[:,0]-sample[:,1]>=25]),('rim',sample)]:
 p[name+'_k']=np.linspace(.12,1.28 if name!='rim' else 1.04,33)
 p[name+'_c']=np.quantile(s,np.linspace(.48 if name=='rim' else .06,1,33),axis=0)
 print(name,p[name+'_c'][::16])
p['sleeve_c']=p['tab_c']*[.76,1.1,1.14]
n=np.load('newcal.npz')
for k in('hood_k','mantle_k'):p[k]=n[k]
D=Path('.');l=p;x=np.linspace(0,1,33)
for n,q in dict(hood=[[6,3,0],[85,40,4],[168,78,3],[222,108,2],[238,140,30]],mantle=[[6,3,0],[78,36,3],[128,53,2],[180,79,2],[222,116,14]]).items():
    q=np.array(q,float);l[n+'_c']=np.stack([np.interp(x,[0,.25,.5,.75,1],q[:,j]) for j in range(3)],1)
np.savez(D/'tones.npz',**l)
