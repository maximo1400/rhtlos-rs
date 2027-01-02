"""Longbow guard. Preserve the hand, arrow and string tracks of Archer00."""
from math import cos, sin, tau
import numpy as np
from base_archer import Mesh, figure as fitted, joints, unit, lerp


class Archer(Mesh):
    def loft(self, mat, rings, sides=20, **kw):
        if mat == 'helm' and len(rings) == 6:
            # Elliptical skullcap with a rounded crown above the rolled band.
            p,x,y = rings[0]
            z = unit(rings[1][0]-p)
            def profile(rows):
                return [(p+z*h-y*h*.014,x*w,y*w) for h,w in rows]
            super().loft('helm',profile([(0,.99),(.9,.99),(1.8,.94),
                         (2.55,.84),(3.35,.67),(3.9,.46),(4.2,.25),(4.29,.04)]),64)
            super().loft('brass',profile([(-.1,1),(-.02,1.045),(.42,1.045),(.53,1)]),64)
            for i in range(12):
                a = tau*i/12
                self.oval('brass',p+z*.26+1.05*(x*cos(a)+y*sin(a)),
                          (unit(x),unit(y),z),(.15,.15,.15),10,5)
            return
        if mat == 'skin' and len(rings)==3 and np.linalg.norm(rings[0][1]) > .8:
            # Rounded jaw widening continuously into the temples.
            a,b,c = rings
            dz = unit(c[0]-b[0])
            rings = [(a[0]-.42*dz,a[1]*.67,a[2]*.6),a,
                     (lerp(a[0],b[0],.5),b[1]*.87,b[2]*.86),b,c]
        if mat == 'ridge':
            return  # The original rounded helmet had a short crest.
        if mat in ('tab','waist','trim','mantle'):
            width = .68 if mat == 'mantle' else .81
            rings = [(p,x*width,y*(1.04 if mat == 'mantle' else .94)) for p,x,y in rings]
        if mat == 'hood' and len(rings)==4:
            rings = [(p,x*w,y*w) for (p,x,y),w in zip(rings,(.72,.85,1,1))]
        if mat == 'mantle':
            p,x,y = rings[-1]
            axis = unit(np.cross(x,y))
            # Recess the front drape above the badge.
            rings = [(a+axis*h,b,c+axis*v) for (a,b,c),h,v in
                     zip(rings,(.65,.65,.25,0),(.9,.65,.25,0))]
            super().loft('mantle',[(p+axis*h,x*w,y*w) for h,w in
                                   [(-.75,1.09),(-.45,1.23),(.18,1.12),(.38,.95)]],48)
        if mat == 'tab':
            rings = [(p,x*(1-.07*(i/(len(rings)-1))**4),y) for i,(p,x,y) in enumerate(rings)]
            kw['shape'] = lambda i,a: 1-.035*cos(7*a+.09*i)**6
        if mat == 'mail' and len(rings)==4:
            mat = 'hose'
        if mat == 'wood' and len(rings)==17:
            super().loft('belt',[(p,1.13*x,1.13*y) for p,x,y in rings[7:10]],32)
        super().loft(mat,rings,max(24,sides*4),**kw)


def build(J,mesh_type=Archer,portrait=None):
    J = J.copy()
    sh = (J['shL']+J['shR'])/2
    z = unit(sh-(J['hiL']+J['hiR'])/2)
    y = unit(np.cross(z,J['shR']-J['shL']))
    x = np.cross(y,z)
    for s in 'LR':
        J['sh'+s] = lerp(sh,J['sh'+s],.68)-z*.38
        if not J.get('bowF',[0])[0]:
            elbow = J['el'+s]
            J['el'+s] = elbow-x*.22*x.dot(elbow-sh)
    # Level the chin in the idle pose, keeping the fitted aiming direction.
    if not J.get('bowF',[0])[0]:
        f = unit(J.get('face',y))
        J['face'] = unit(f-z*max(0,f.dot(z)-.18)*.8)
    J['head'] = J['head']+.65*z
    m = fitted(J,mesh_type)
    m.line = .17
    for s in 'LR':
        e,w = J['el'+s],J['wr'+s]
        h = J['ha'+s]
        along = unit(h-w)
        across = unit(np.cross(along,z if abs(along.dot(z))<.9 else x))
        normal = np.cross(along,across)
        for j in range(4):
            p = h+normal*(j-1.5)*.51
            m.tube('hand',[p-.45*along+.77*across,p+.35*along+.7*across,
                           p+.64*along,p+.28*along-.71*across],[.36,.36,.34,.27],10,up=normal)
        m.oval('hand',h-.65*along+normal*.9,(across,normal,along),(.68,.53,.84),10,5)
        m.tube('belt',[lerp(e,w,t) for t in (.27,.31,.45,.75,.89,.93)],
               [1.66,1.81,1.7,1.55,1.54,1.4],16)
        for t,r in ((.32,1.83),(.83,1.6)):
            m.tube('trim',[lerp(e,w,t),lerp(e,w,t+.035)],r,12)
    # The diagonal quiver strap lies against the chest above the badge.
    m.tube('case',[sh+x*a+y*b+z*h for a,b,h in
                   [(-4.35,1.5,1),(-4,4.7,-1),(-2,5.5,-2.8),
                    (1,4.8,-4.6),(3,4.05,-6.4),(4,3.45,-7.8),(4.3,1,-9)]],[(.6,.22)]*7,12,up=y)
    m.oval('brass',sh-x*1.46+y*5.65-z*3.18,(x,y,z),(.72,.24,.64),8,4)
    center = sh+y*4.55-z*7.55
    points = [(0,3.2),(.43,.48),(2.05,0),(.43,-.48),(0,-3.2),(-.43,-.48),(-2.05,0),(-.43,.48)]
    i = len(m.v)
    for a,h in [(0,0)]+points:
        m.v.append(center+x*a+z*h+y*(.1*h-.045*a*a))
        m.t.append((a,h,0))
        m.d.append(0.)
        m.w.append(.08)
    for j in range(8):
        m.f.append((i,i+1+j,i+1+(j+1)%8))
        m.m.append('star')
    c = J['head']-z*1.32
    f = unit(J.get('face',y+z*.42))
    r = unit(np.cross(f,z))
    u = np.cross(r,f)
    m.head_frame = c,r,f,u
    if portrait is not None:
        portrait(m,c,r,f,u)
        return m
    for sign in (-1,1):
        m.tube('hair',[c+r*sign*a+f*b+u*h for a,b,h in
                       [(.26,2.76,-.05),(.83,2.66,.13),(1.45,2.19,.06)]],
               [.11,.19,.08],10,up=f)
    m.oval('smile',c+f*2.63-u*2.14,(r,f,u),(.61,.16,.105),10,4)
    return m


figure = build
