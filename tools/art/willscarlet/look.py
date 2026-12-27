import sys;sys.path.insert(0,'tools')
from rhsprites import *
import numpy as np
from PIL import Image
B=SpriteBank();o=read_rhs(DATA_DIR/'Characters'/__import__('os').getenv('CHARACTER','WillScarlet.rhs'))[0]
G=o['groups'];byid={}
for i,g in enumerate(G): byid.setdefault(g['flags'],[]).append(g)
print({k:(len(v),len(v[0]['frames'])) for k,v in byid.items() if k<20 or k==134})
def cell(f,x0=95,y0=65,W=110,H=110):
    r=B.decode(f[0])
    c=np.zeros((H,W,4),np.uint8)
    if r is None: return c,False
    w,h,px=r;a=np.frombuffer(px,np.uint8).reshape(h,w,4);X,Y=f[2]-x0,f[3]-y0
    y1,x1=max(Y,0),max(X,0);s=a[y1-Y:H-Y,x1-X:W-X];c[y1:y1+s.shape[0],x1:x1+s.shape[1]]=s;return c,True
