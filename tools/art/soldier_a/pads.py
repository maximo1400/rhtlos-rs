"""pads.py : the cell each picture needs: pads.json {id: 0 or 25}, by the box of its originals."""
import sys,json;sys.path.insert(0,'/home/max/.cache/robinhood-rs/remake/soldier_a')
from sl import *
K=np.load(W_/'all/key.npy');al=np.load(W_/'all/al.npy');o={};far=0
for n,(a,k,i) in enumerate(K):
    y=np.nonzero((al[n]>200).any((0,2)))[0];x=np.nonzero((al[n]>200).any((0,1)))[0]   # window 70,45; cell 95..205, 65..175
    e=max(25+3-x[0],x[-1]-(135-4),20+3-y[0],y[-1]-(130-4));o[int(i)]=0 if e<=0 else 25;far=max(far,e)
json.dump(o,open(W_/'pads.json','w'));print('need a wide cell',sum(v>0 for v in o.values()),'of',len(o),'most',far)
