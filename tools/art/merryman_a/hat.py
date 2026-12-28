"""writes model.py from model.hat4.py with the one-piece cap; hair and face darker under the brim"""
import sys;from pathlib import Path
import numpy as np
D=Path(__file__).resolve().parent;t=(D/'model.hat4.py').read_text().split('\n')
i=next(k for k,l in enumerate(t) if l.strip().startswith("head('hood',[(.3"));ind=t[i][:len(t[i])-len(t[i].lstrip())]
t[i:i+2]=[ind+"cap=[(1.2,0,3.3,3.5,.5),(.7,0,4.05,4.1,.92),(1.3,0,4.3,4.25,.86),(2.2,-.1,4.15,4.15,.6),(3.1,-.3,3.6,3.7,.3),(3.9,-.5,2.5,2.7,.08),(4.25,-.5,.9,1,0)]",
 ind+"m.loft('hood',[(c+f*d+u*h,r*w,f*q+u*.15) for h,d,w,q,e in cap],24,shape=lambda i,a:1+cap[i][4]*max(0,sin(a))**4)"]
j=next(k for k,l in enumerate(t) if l.strip().startswith("def head("))
t[j]="    def head(mat,rows,**kw):m.loft(mat,[(c+f*d+u*j,r*rw,f*rd) for j,d,rw,rd in rows],12,**kw)"
for k in range(j+1,j+3):
    if "head('skin'" in t[k]:t[k]=t[k].rstrip()[:-1]+(",dark=lambda t,a:.62*min(1,t*1.5))" if '-3.85' in t[k] else ",dark=lambda t,a:.35)")
s='\n'.join(t)
for a,b in (("m.tube('skin',[sh,c-u*2],[2.58,2.48],10)","m.tube('mantle',[sh,c-u*2.6],[2.3,2.3],10)"),
 ("m.oval('tie',at(0,6.5,-3.4),(x,y,z),(1.44,.69,1.31),8,4)","m.oval('tab',c-u*5.5+f*2.7,(r,f,u),(1.7,1.3,1.6),10,6);[m.oval('tie',c-u*5.4+f*2.75+r*j*1.8,(r,f,u),(.55,1.3,1.6),8,4) for j in (-1,1)]")):
    assert s.count(a)==1,a;s=s.replace(a,b)
(D/'model.py').write_text(s)
l=dict(np.load(D/'tones.hat4.npz'));l['hair_c']=l['hair_c']*.55;x=np.linspace(0,1,33);q=np.array([[6,3,0],[92,44,3],[176,82,2],[216,104,1],[232,116,6]],float);l['hood_c']=np.stack([np.interp(x,[0,.25,.5,.75,1],q[:,j]) for j in range(3)],1);np.savez(D/'tones.npz',**l)
