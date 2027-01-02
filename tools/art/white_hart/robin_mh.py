"""White Hart Robin with the young HM08 head and the detailed field costume."""
from pathlib import Path
import os
import numpy as np
from base_robin import unit, joints, lerp, tau, cos, sin
import hart_robin
import sculpt
from sculpt import stroke

allow_margin = True
with np.load(Path(__file__).with_name('robin_head.npz')) as data:
    points, faces = data['points'], data['faces']


# Relax the mouth corners and narrow the smile without moving the chin.
points=points.copy()
x,y,h=points.T.copy()
corner=np.exp(-((h+2.42)/.62)**2-((abs(x)-1.30)/.79)**2)*np.clip(y-1.52,0,1)
points[:,2]-=(.27+.035*np.sign(x))*corner
points[:,0]-=.19*np.sign(x)*corner


def facial_hair(style):
    if style == 'clean':
        return ['portrait']*len(faces)
    if style not in ('stubble','beard'):
        raise ValueError('ROBIN_BEARD must be clean, stubble or beard')
    a,y,z=points.T
    u=np.abs(a)
    # Follow the cheek line up into the sideburns. Leave the lips clear.
    top=-2.64+.43*np.maximum(u-1.1,0)+.54*np.maximum(2.4-y,0)
    jaw=(z<top)&(y>.33)&(z<-.73)&((u>1.17)|(z< -3.19+.16*u))
    moustache=(u<1.32)&(z< -2.03-.23*u)&(z> -2.48-.12*u)&(y>2.72)&(u>.055)
    patch=(u<.36)&(z< -3.02)&(z> -3.48)&(y>2.7)
    cover=(jaw|moustache|patch)
    if style=='stubble':
        cover &= (z<top-.16)|(moustache&(z< -2.26))|patch
    if style=='beard':
        # Taper the short beard at its edges, with more volume below the chin.
        amount=cover.astype(float)
        for _ in range(5):
            amount=np.bincount(faces.ravel(),np.repeat(amount[faces].mean(1),4))/np.bincount(faces.ravel())
        points[:,0]+=.12*np.sign(a)*amount
        points[:,1]+=.14*amount
        points[:,2]-=.26*amount*np.clip(-z-3.2,0,1)
    return np.where(cover[faces].sum(1)>=2,style,'portrait').tolist()


face_materials=facial_hair(os.environ.get('ROBIN_BEARD','clean'))


def hair(m,at,side,front):
    # Short swept waves above the ear, longer S curves at the nape.
    from base_robin import fine,curve
    m.loft('hair',fine([(at(0,y,z),side*w,front*d) for z,y,w,d in [
        (-3.55,-2.12,1.7,1.2),(-2.25,-1.97,2.64,2.22),
        (.2,-1.22,2.88,2.83),(2.15,-.64,2.93,3.12)]],5),26)
    for q in (-1,1):
        def wave(path,widths,accent=True):
            pts=curve([at(q*a,b,h) for a,b,h in path],6)
            r=np.interp(np.linspace(0,len(path)-1,len(pts)),range(len(path)),widths)
            m.tube('hair',pts,r,12)
            if accent:
                ridge=[v+w*(side*q*.93+front*.34) for v,w in zip(pts,r)]
                m.tube('lock',ridge,r*.115,6)
        wave([(1.2,2.4,2),(2.12,2.25,1.15),(2.64,1.67,.64),
              (2.78,1.23,-.05),(2.65,1.5,-.73)], [.15,.49,.42,.23,.018])
        wave([(2.12,1.93,1.88),(2.8,1.48,1.04),(3.08,.52,.77),
              (3.18,-.32,.85),(3.29,-1.09,.43)], [.33,.49,.45,.31,.018])
        if q > 0:
            wave([(2.23,2.01,1.67),(2.45,2.26,1.06),(2.26,2.59,.64),
              (2.02,2.72,.65)], [.25,.29,.14,.01],False)
        for i in range(7):
            t=i/6
            roll=np.sin(i*2.42+q*.63)
            a=2.91*np.cos(t*1.38)
            b=-.92-2.64*np.sin(t*1.38)
            z=-2.17-1.56*t+.47*roll
            wave([(a*.82,b+.24,1.9),(a,b+.12,.82),(a+.24,b-.4+.28*roll,.08+.42*roll),
                  (a+.23+.17*roll,b-.78,z*(.48+.16*roll)),(a+.39,b-.45+.27*roll,z*.86),
                  (a+.54+.26*roll,b-1.01,z),(a+.42+.25*roll,b-1.62,z+.42+.32*roll)],
                 [.24,.55,.62,.66,.48,.27,.012],i%2==0)
        wave([(2.55,-.33,1.52),(3.1,-.88,1.02),(3.46,-1.73,.45),
              (3.38,-2.67,.16),(3.04,-3.12,.37)], [.3,.4,.32,.17,.012])
        wave([(2.6,-.69,-.7),(2.88,-.82,-1.58),(2.69,-.53,-2.34),
              (2.86,-1.1,-2.95),(3.17,-1.69,-2.79)], [.21,.52,.42,.25,.015])


def face(m):
    center, front, up = m.hq
    side = unit(np.cross(front,up))
    axes = (side,front,up)
    start = len(m.v)
    m.v.extend(center + points @ axes)
    m.t.extend(points)
    m.f.extend(map(tuple,faces+start))
    m.m.extend(face_materials)
    m.d.extend([0.]*len(points))
    m.w.extend([.06]*len(points))

    def at(x,y,z):
        return center + side*x + front*y + up*z

    before = m.line
    m.line = .028
    for q in (-1,1):
        lift = .13 if q > 0 else 0.
        def line(mat,path,radii):
            stroke(m,mat,[at(q*x,y,z) for x,y,z in path],radii,6,8)
        def dot(mat,x,y,z,r):
            m.oval(mat,at(q*x,y,z),axes,r,16,10)
        dot('sclera',1.146,2.475,-.079,(.585,.556,.549))
        dot('iris',1.117,3.018,-.11,(.26,.05,.263))
        dot('eye',1.117,3.061,-.11,(.15,.031,.16))
        dot('white',1.117+q*.08,3.088,-.019,(.05,.02,.055))
        line('hair',[(.37,3.38,.38),(.88,3.35,.53+lift),(1.43,3.21,.61+lift),
                     (1.8,3.02,.57+lift),(2.14,2.65,.38)],[.025,.149,.155,.108,.012])
        line('smile',[(0,3.49,-2.68),(.32,3.42,-2.69),(.70,3.22,-2.68),
                      (.99,3.08,-2.69+lift*.72),(1.16,2.95,-2.68+lift*1.06)],
             [.044,.057,.055,.041,.009])
    m.line = before
    hair(m,at,side,front)


def build(j):
    return sculpt.build(j,face_builder=face, costume=hart_robin, brim_extension=.92)


figure = build
