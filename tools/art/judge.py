"""judge.py FOLDER: compares the painted pictures (out3) with the original in COLOUR, body part on body part (an outline can match while the
pose is nonsense). Writes FOLDER/judge.txt, worst first: key, mean, worst direction. 0 = same, above LIMIT (0.30) look at it."""
import sys,io,os,contextlib;from pathlib import Path
D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D)]
import numpy as np;from PIL import Image
from scipy.ndimage import uniform_filter
from multiprocessing import get_context
with contextlib.redirect_stdout(io.StringIO()):from look import byid,B
def org(f):
    w,h,px=B.decode(f[0]);s=np.frombuffer(px,np.uint8).reshape(h,w,4).astype(float);o=np.zeros((110,110,4));X,Y=f[2]-95,f[3]-65
    y0,y1,x0,x1=max(0,-Y),min(h,110-Y),max(0,-X),min(w,110-X);o[y0+Y:y1+Y,x0+X:x1+X]=s[y0:y1,x0:x1];o[...,3]=o[...,3]>200;return o
def dist(o,n):
    """both 110x110 rgb 0..255 + alpha 0..1; colours are compared after a 3-pixel blur, so small shifts cost little"""
    q=[]
    for p in (o,n):
        a=uniform_filter(p[...,3],3);c=np.stack([uniform_filter(p[...,i]*p[...,3],3) for i in range(3)],-1)/np.maximum(a,1e-3)[...,None];q.append((c,a>.5))
    (c,a),(e,b)=q;u=a|b;d=np.where(a&b,np.minimum(np.linalg.norm(c-e,axis=-1)/200,1),1.);return d[u].mean() if u.any() else 0
def one(key):
    a,k=map(int,key.split('_'));im=Image.open(D/'out3'/f'{key}.png');U=im.width//4;p=(U//4-110)//2;r=[]
    for d in range(min(16,len(byid[a]))):
        t=np.asarray(im.crop((d%4*U,d//4*U,(d%4+1)*U,(d//4+1)*U))).astype(float).reshape(U//4,4,U//4,4,4);al=t[...,3:]/255;A=al.mean((1,3));c=(t[...,:3]*al).mean((1,3))/np.maximum(A,1e-3)
        n=np.dstack([c,A>=.45])[p:p+110,p:p+110];r.append(dist(org(byid[a][d]['frames'][k]),n))
    return np.mean(r),max(r),key
if __name__=='__main__':
    keys=[p.stem for p in (D/'out3').glob('*_*.png') if '.tmp' not in p.name]
    if len(sys.argv)>2:keys=sys.argv[2:]
    with get_context('fork').Pool(int(os.getenv('JOBS',3))) as P:L=sorted(P.map(one,keys,4),reverse=True)
    t=''.join(f'{k} {m:.3f} {w:.3f}\n' for m,w,k in L)
    if len(sys.argv)>2:print(t)
    else:
        (D/'judge.txt').write_text(t);v=[l[0] for l in L];print(len(v),'median',round(float(np.median(v)),3),'above .30:',sum(x>.3 for x in v))
