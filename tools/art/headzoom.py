"""headzoom.py FOLDER OUT.png KEY [Y0 Y1 X0 X1]: the head from 8 directions, original above ours, at 12x"""
import sys,io,contextlib;from pathlib import Path
D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D)]
import numpy as np;from PIL import Image
with contextlib.redirect_stdout(io.StringIO()):from look import byid,B
ak=sys.argv[3];a,k=map(int,ak.split('_'));y0,y1,x0,x1=map(int,sys.argv[4:8]) if len(sys.argv)>7 else (32,56,44,68);q=12
im=Image.new('RGB',(8*(x1-x0)*q+70,2*(y1-y0)*q+10),(120,130,100));t0=Image.open(D/'out3'/f'{ak}.png');U=t0.width//4;p=(U//4-110)//2*4
for i,d in enumerate((8,7,6,4,2,0,12,10)):
    f=byid[a][d]['frames'][k];w,h,px=B.decode(f[0]);s=np.frombuffer(px,np.uint8).reshape(h,w,4).copy();s[s[...,3]<200]=0
    o=Image.new('RGBA',(110,110));o.paste(Image.fromarray(s),(f[2]-95,f[3]-65))
    t=t0.crop((d%4*U+p,d//4*U+p,d%4*U+p+440,d//4*U+p+440)).resize((220,220),Image.BOX)
    for r,v in enumerate((o.crop((x0,y0,x1,y1)),t.crop((2*x0,2*y0,2*x1,2*y1)))):
        v=v.resize(((x1-x0)*q,(y1-y0)*q),0);im.paste(v,(i*((x1-x0)*q+10),r*((y1-y0)*q+10)),v)
im.save(sys.argv[2])
