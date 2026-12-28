"""orange.py FOLDER H0 H1 [KEY..]: brightness quantiles of pixels of one hue (degrees), original and ours (out3)"""
import sys,io,contextlib,colorsys;from pathlib import Path
D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D)]
import numpy as np;from PIL import Image
with contextlib.redirect_stdout(io.StringIO()):from look import byid,B
h0,h1=map(float,sys.argv[2:4]);K=sys.argv[4:] or ['2_2','5_1','52_8','60_2','76_2','104_2']
def pick(p):
    p=p.astype(float);M=p.max(1);m=p.min(1);r,g,b=p.T;h=60*(g-b)/np.maximum(r-b,1);ok=(r>=g)&(g>=b)&(M-m>.72*M)&(M>30)&(h>=h0)&(h<=h1);return p[ok],ok.sum()
o=[];t=[]
for ak in K:
    a,k=map(int,ak.split('_'));im=np.asarray(Image.open(D/'out3'/f'{ak}.png'))
    for d in range(16):
        w,h,px=B.decode(byid[a][d]['frames'][k][0]);s=np.frombuffer(px,np.uint8).reshape(-1,4);o.append(s[s[:,3]>200][:,:3])
    v=im.reshape(-1,4);t.append(v[v[:,3]>200][:,:3])
for n,s in(('original',o),('ours',t)):
    s=np.concatenate(s);q,c=pick(s);q=q[np.argsort(q@[.3,.59,.11])];print(n,'share',round(c/len(s),3),[q[int(f*(len(q)-1))-20:int(f*(len(q)-1))+21].mean(0).astype(int).tolist() for f in(.1,.25,.5,.75,.9)])
