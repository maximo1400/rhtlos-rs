import sys;sys.path.insert(0,'tools')
from rhsprites import *
import numpy as np
from PIL import Image
B=SpriteBank();o=read_rhs(DATA_DIR/'Characters'/'RobinHood.rhs')[0]
G=o['groups'];byid={}
for i,g in enumerate(G): byid.setdefault(g['flags'],[]).append(g)
print({k:(len(v),len(v[0]['frames'])) for k,v in byid.items() if k<20 or k==134})
def cell(f,x0=95,y0=65,W=110,H=110):
    r=B.decode(f[0])
    c=np.zeros((H,W,4),np.uint8)
    if r is None: return c,False
    w,h,px=r;a=np.frombuffer(px,np.uint8).reshape(h,w,4);X,Y=f[2]-x0,f[3]-y0
    y1,x1=max(Y,0),max(X,0);s=a[y1-Y:H-Y,x1-X:W-X];c[y1:y1+s.shape[0],x1:x1+s.shape[1]]=s;return c,True
if __name__=='__main__':
  bg=Image.new('RGBA',(110*8,110*6),(120,130,100,255))
  def put(f,c,r):
    a,ok=cell(f)
    if not ok:print('raw',f)
    im=Image.fromarray(a);bg.alpha_composite(im,(110*c,110*r))
  for d in range(16): put(byid[3][d]['frames'][0],d%8,d//8)
  for k in range(22): 
    if k<8: put(byid[6][6]['frames'][k*22//8],k,2); put(byid[6][2]['frames'][k*22//8],k,3);put(byid[6][8]['frames'][k*22//8],k,4);put(byid[6][12]['frames'][k*22//8],k,5)
  bg.convert('RGB').crop((0,0,880,660)).resize((1760,1320),0).save('/home/max/.cache/robinhood-rs/remake/robin/orig.png')
  print([ (g['frames'][0][1:4]) for g in byid[3][:3]], [f[1] for f in byid[6][0]['frames']], [f[1] for f in byid[3][0]['frames']],[f[1] for f in byid[0][0]['frames']])
