"""side.py FOLDER OUT.png [A_K:D ...]: original | painted (out3), shown at 5x"""
import sys,io,contextlib;from pathlib import Path
D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D)]
import numpy as np;from PIL import Image
with contextlib.redirect_stdout(io.StringIO()):from look import byid,B
E=sys.argv[3:];n=4;im=Image.new('RGB',(n*560,-(-len(E)//n)*400),(120,130,100))
for i,e in enumerate(E):
    ak,d=e.split(':');d=int(d);a,k=map(int,ak.split('_'));f=byid[a][d]['frames'][k];w,h,px=B.decode(f[0]);X,Y=i%n*560,i//n*400
    o=Image.new('RGBA',(110,110));s=np.frombuffer(px,np.uint8).reshape(h,w,4).copy();s[s[...,3]<200]=0;o.paste(Image.fromarray(s),(f[2]-95,f[3]-65));o=o.resize((220,220),0)
    t=Image.open(D/'out3'/f'{ak}.png');U=t.width//4;p=(U//4-110)//2*4;t=t.crop((d%4*U+p,d//4*U+p,d%4*U+p+440,d//4*U+p+440)).resize((220,220),Image.BOX)
    for q,v in enumerate((o,t)):v=v.crop((45,35,157,190)).resize((280,387),0);im.paste(v,(X+q*280,Y),v)
im.save(sys.argv[2])
