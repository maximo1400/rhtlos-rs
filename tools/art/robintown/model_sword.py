"""What the staff fight needs besides build(): no sword (he fights with his long staff), but the arrow that hits him in animation 104.
Joints ar0 (feathered end) and ar1 (point); NaN where there is no arrow. Materials used: bow, strap, fletch (all in bake.py already)."""
import numpy as np
from model import unit,lerp,tau,cos,sin
def has_arrow(J): return 'ar0' in J and np.isfinite(J['ar0']).all()
def add_arrow(m,J):
    if not has_arrow(J): return m
    a,b=J['ar0'],J['ar1'];d=unit(b-a);x=unit(np.cross(d,(0,0,1.) if abs(d[2])<.9 else (1.,0,0)));y=np.cross(d,x);old=m.line;m.line=.2
    m.tube('bow',[a,lerp(a,b,.5),b-d*1.2],[.36,.38,.36],6)
    m.tube('strap',[b-d*1.6,b-d*1.1,b],[.3,.6,.1],6)
    for k in range(3):
        v=x*cos(k*tau/3)+y*sin(k*tau/3);m.tube('fletch',[a+d*.3,a+d*.9+v*.5,a+d*3.+v*.45,a+d*3.9],[(.12,.45),(.14,.75),(.14,.6),(.12,.3)],6,up=np.cross(v,d))
    m.line=old;return m
