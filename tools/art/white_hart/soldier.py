"""The North Star guard. All ornament follows the fitted soldier's local axes."""
from math import tau, sin, cos
import numpy as np
from base_soldier import Mesh, build as fitted, joints, unit, lerp, heater, arch, CV


class Guard(Mesh):
    def loft(self, mat, rings, sides=20, **kw):
        if mat == 'helm' and len(rings) == 8:
            # Slightly rounded tip and a rolled brass brow.
            p, x, y = rings[1]
            z = unit(rings[2][0]-p)
            super().loft('brass', [(p+z*h,x*w,y*w) for h,w in
                                   [(-.18,1),(-.1,1.09),(.56,1.09),(.65,1)]],48)
            for i in range(14):
                a = tau*i/14
                self.oval('brass',p+z*.23+1.1*(x*cos(a)+y*sin(a)),
                          (unit(x),unit(y),z),(.16,.16,.16),10,5)
            sides = 48
        elif mat == 'hood' and sides == 20:
            p,x,y = rings[0]
            d = rings[1][0]-p
            rings = [(p-.22*d,x*1.58,y*1.52),(p,x*1.5,y*1.44),
                     (p+.46*d,x*1.18,y*1.19),*rings[1:]]
            super().loft('hem',[(p-.08*d,x*1.57,y*1.53),(p+.12*d,x*1.5,y*1.46)],48)
        elif mat == 'plate' or mat == 'garter':
            return
        elif mat == 'mail' and len(rings) == 17:
            # Hose disappears into turned-down boot cuffs below the knee.
            mat = 'hose'
            super().loft('shoe', [(p,x*w,y*w) for (p,x,y),w in
                                  zip(rings[10:],(1.26,1.15,1.11,1.18,1.1,1.22,1.1))],36)
            p,x,y = rings[10]
            d = rings[11][0]-p
            super().loft('shoe',[(p+d*h,x*w,y*w) for h,w in
                                 [(-.2,1.24),(-.12,1.45),(.9,1.32),(1,1.1)]],36)
        elif mat == 'tab':
            p,x,y = rings[-1]
            q = lerp(rings[-2][0],p,.65)
            super().loft('hem',[(q,1.08*x,1.08*y),(p,1.06*x,1.06*y)],32)
        super().loft(mat,rings,max(sides*2,24) if mat!='blade' else 4,**kw)


def heraldry(m,J):
    c,n = J['shC'],unit(J['shN'])
    u = J['shU']-c
    u = unit(u-n*u.dot(n))
    r = np.cross(u,n)
    def point(x,y,h=.62):
        return c+r*x+u*y+n*(h-CV*x*x)
    # Subdivide along the rays so the enamel follows the curved wood.
    corners = [(0,10.5),(1.45,2),(7,.5),(1.45,-1),(0,-11.8),
               (-1.45,-1),(-7,.5),(-1.45,2)]
    for i, tip in enumerate(corners):
        start = len(m.v)
        for t in np.linspace(0,1,13):
            for end in (tip,corners[(i+1)%8]):
                x,y = lerp(np.array([0,.5]),np.array(end),t)
                m.v.append(point(x,y,.62+.28*(1-t)))
                m.t.append((x,y,0))
                m.w.append(.1)
                m.d.append(0.)
        for b in range(start,start+24,2):
            m.f.append((b,b+1,b+3,b+2))
            m.m.append('star' if i%2 else 'facet')
    for sign in (-1,1):
        edge = [point(sign*(heater(y)-.36),y) for y in np.linspace(-14.65,11.35,28)]
        m.tube('shedge',edge,.44,12,up=n)
        for p in edge[2::5]:
            m.oval('brass',p+n*.32,(r,u,n),(.3,.3,.24),10,5)
    m.tube('shedge',[point(x,arch(x)-.36) for x in np.linspace(-8.4,8.4,24)],.48,12,up=n)


def original_face(m,c,x,f,z):
    for sign in (-1,1):
        for h,w in ((-1.47,1.18),(.29,1.55)):
            m.tube('hair',[c+f*(3.69-.57*t*t)+x*sign*(.12+w*t)+z*(h+(.3 if h>0 else -.54)*t)
                           for t in np.linspace(0,1,5)],[.15,.26,.24,.17,.06],12,up=f)


def build(J,mesh_type=Guard,face=None):
    J = J.copy()
    shoulder = (J['shL']+J['shR'])/2
    offset = .055*(shoulder-J['hd'])
    for key in ('hd','hu','hf'):
        J[key] = J[key]+offset
    # Raise the gaze only while upright, preserving the local head frame.
    up = unit(shoulder-(J['hiL']+J['hiR'])/2)
    forward = J['hf']-J['hd']
    J['hf'] = J['hf'] + .24*max(0,up[2])*np.linalg.norm(forward)*up
    m = fitted(J,mesh_type,width=.89,detail=3,stripes=(4,5,6))
    c = J['hd']
    f = unit(J['hf']-c)
    x = unit(np.cross(f,J['hu']-c))
    z = np.cross(x,f)
    if face is None:
        original_face(m,c,x,f,z)
    if 'shC' in J:
        heraldry(m,J)
        # Scale the entire assembly around the grip, including trim and straps.
        start = next(i for face,mat in zip(m.f,m.m) if mat=='shield' for i in face)
        m.v[start:] = list(J['shC'] + .87*(np.asarray(m.v[start:])-J['shC']))
    # Add the fitted portrait only after resizing the shield and its straps.
    if face is not None:
        face(m,c,x,f,z)
    return m


figure = build
