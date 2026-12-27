"""heads.py FOLDER OUT.png KEY D...: the head, original over ours, large"""
import sys,io,contextlib;from pathlib import Path
D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D)]
import numpy as np;from PIL import Image
with contextlib.redirect_stdout(io.StringIO()):from look import byid,B
z=np.load(D/'poses.npz');nm=[str(n) for n in z['names']];ak=sys.argv[3];h_=z[ak][nm.index('head')];E=list(map(int,sys.argv[4:]));im=Image.new('RGB',(len(E)*250,500),(120,130,100));a,k=map(int,ak.split('_'))
for i,d in enumerate(E):
    f=byid[a][d]['frames'][k];w,h,px=B.decode(f[0]);o=Image.new('RGBA',(110,110));s=np.frombuffer(px,np.uint8).reshape(h,w,4).copy();s[s[...,3]<200]=0;o.paste(Image.fromarray(s),(f[2]-95,f[3]-65))
    t=Image.open(D/'out3'/f'{ak}.png');U=t.width//4;p=(U//4-110)//2*4;t=t.crop((d%4*U+p,d//4*U+p,d%4*U+p+440,d//4*U+p+440)).resize((220,220),Image.BOX)
    c,q=np.cos(d*np.pi/8),np.sin(d*np.pi/8);x=h_[0]*c+h_[1]*q+55+z['cam'][1];y=-(-h_[0]*q+h_[1]*c)*.573576-h_[2]*.819152+85+z['cam'][2]
    for j,(v,m) in enumerate(((o,1),(t,2))):v=v.crop((int((x-10)*m),int((y-10)*m),int((x+10)*m),int((y+10)*m))).resize((240,240),0);im.paste(v,(i*250,j*250),v)
im.save(sys.argv[2])
