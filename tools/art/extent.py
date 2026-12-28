"""extent.py FOLDER [KEY..]: top, bottom and height of the figure in original pixels, original against ours (out3), mean of 16 directions"""
import sys,io,contextlib;from pathlib import Path
D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D)]
import numpy as np;from PIL import Image
with contextlib.redirect_stdout(io.StringIO()):from look import byid,B
for ak in sys.argv[2:] or ['2_2','3_1','5_1','10_1']:
    p=D/'out3'/f'{ak}.png'
    if not p.exists():continue
    a,k=map(int,ak.split('_'));t=np.asarray(Image.open(p))[...,3];U=t.shape[0]//4;q=(U//4-110)//2*4;o=[];m=[]
    for d in range(16):
        f=byid[a][d]['frames'][k];w,h,px=B.decode(f[0]);s=np.frombuffer(px,np.uint8).reshape(h,w,4)[...,3]>200
        # rows wide enough to be body, not bow tip
        r=np.flatnonzero(s.sum(1)>=5);o.append((r[0]+f[3]-65,r[-1]+f[3]-65))
        v=t[d//4*U+q:d//4*U+q+440,d%4*U+q:d%4*U+q+440]>128;r=np.flatnonzero(v.sum(1)>=20)/4;m.append((r[0],r[-1]))
    o=np.mean(o,0);m=np.mean(m,0);print(ak,'original',o.round(1),round(o[1]-o[0],1),'ours',m.round(1),round(m[1]-m[0],1))
