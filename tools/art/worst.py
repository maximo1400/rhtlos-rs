"""worst.py FOLDER OUT.png A_K:D ... : original beside the packed picture, twice the size"""
import sys,io,contextlib;from pathlib import Path
D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D),str(D.parent/'robin')]
import numpy as np;from PIL import Image,ImageDraw
import rhc
sys.path.remove(str(D.parent/'robin'))
with contextlib.redirect_stdout(io.StringIO()):from look import *
E=sys.argv[3:];cols=7;S=260;im=Image.new('RGB',(cols*2*S,-(-len(E)//cols)*S),(120,130,100));g=ImageDraw.Draw(im)
for i,e in enumerate(E):
    ak,d=e.split(':');a,k=map(int,ak.split('_'));f=byid[a][int(d)]['frames'][k];w,h,px=B.decode(f[0]);x,y=i%cols*2*S,i//cols*S
    o=Image.fromarray(np.frombuffer(px,np.uint8).reshape(h,w,4)).resize((2*w,2*h),0);n=Image.fromarray(rhc.rgba(rhc.read(f[0],D/'pack/Characters')[0],2*w,2*h))
    for q,p in enumerate((o,n)):im.paste(p,(x+q*S+(S-2*w)//2,y+(S-2*h)//2+6),p)
    g.text((x+4,y+2),e,fill='white')
im.save(sys.argv[2])
