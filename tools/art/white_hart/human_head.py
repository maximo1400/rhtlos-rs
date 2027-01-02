from pathlib import Path
import numpy as np
from base_officer import unit

with np.load(Path(__file__).with_name("officer_head.npz")) as data:
    points=data["points"]
    faces=data["faces"]

def head(m,J,Xc,Yc,Zc):
    o=J["head"]
    f=unit(J["hdf"]-o)
    x=unit(np.cross(f,J["hdu"]-o))
    u=np.cross(x,f)
    axes=np.array([x,f,u])
    def local(p):
        # Raise the entire face, including the eyes and brows. Keep the crown fixed.
        def ease(t):
            t=np.clip(t,0,1)
            return t*t*(3-2*t)
        v=np.array(p,dtype=float)
        v[...,2]+=.106*ease((v[...,1]+.05)/.53)*ease((9.09-v[...,2])/.83)
        return (v-[0,.55,7.995])*[3.82,3.56,3.86]
    def at(a,b,h):
        return o+local((a,b,h))@axes
    nk=J['neck']
    m.line=.14
    m.tube('skin',[nk-Zc*2.,nk,o+axes.T@np.array([0.,-.6052,-1.1001])],[(2.55,2.5),(2.22,2.22),(1.82,1.85)],8,Yc,dark=.16)
    base=len(m.v)
    p=local(points)
    m.v.extend(o+p@axes)
    m.t.extend(p)
    m.w.extend([.06]*len(p))
    m.d.extend([0.]*len(p))
    m.f.extend(map(tuple,base+faces))
    m.m.extend(['skin']*len(faces))
    m.line=.035
    for q in [-1,1]:
        m.oval('lid',at(.293*q,1.257,8.024),axes,(.57,.538,.55),5,4)
        m.oval('eye',at(.293*q,1.404,8.016),axes,(.22,.06,.213),4,3)
        m.tube('brow',[at(a*q,b,h) for a,b,h in [
            (.079,1.516,8.086),(.2,1.505,8.12),(.348,1.477,8.173),
            (.45,1.413,8.177),(.54,1.32,8.13)]],[.045,.154,.141,.105,.025],4,u)
