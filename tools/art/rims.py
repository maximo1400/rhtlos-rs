"""rims.py FOLDER KEY...: brightness of the outermost ring of original pixels, and of the next one, against the inside: original | ours (out3)"""
import sys,io,contextlib;from pathlib import Path
D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D)]
import numpy as np;from PIL import Image;from scipy.ndimage import distance_transform_edt as edt
with contextlib.redirect_stdout(io.StringIO()):from look import byid,B
Rr=[[],[]]
for ak in sys.argv[2:]:
    a,k=map(int,ak.split('_'));T=Image.open(D/'out3'/f'{ak}.png');U=T.width//4;p=(U//4-110)//2*4
    for d in range(16):
        f=byid[a][d]['frames'][k];w,h,px=B.decode(f[0]);s=np.frombuffer(px,np.uint8).reshape(h,w,4).astype(float);t=np.asarray(T.crop((d%4*U+p,d//4*U+p,d%4*U+p+440,d//4*U+p+440)).convert('RGBa').resize((110,110),Image.BOX)).astype(float)
        for i,(v,m) in enumerate(((s,s[...,3]>200),(t,t[...,3]>128))):
            l=v[...,:3]@[.3,.59,.11]*(255/np.maximum(v[...,3],1));e=edt(np.pad(m,1))[1:-1,1:-1];n=l[e>2.5].mean();Rr[i].append((l[m&(e<=1)].mean()/n,l[(e>1)&(e<=2)].mean()/n,n))
for n,r in zip(('original','ours'),Rr):print(n,'ring 1: %.2f  ring 2: %.2f  inside %.0f'%tuple(np.mean(r,0)))
