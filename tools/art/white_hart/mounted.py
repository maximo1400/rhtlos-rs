"""North Star destrier and rider. Coordinates are in game pixels, +Y forward."""
from math import sin, cos, pi, tau
import numpy as np
from base_knight import Mesh, unit
from knight_mh import build as rider
from mounted_motion import Pose, action

allow_margin = True

X,Y,Z = np.eye(3)
axes = X,Y,Z
def v(*xyz):
    return np.array(xyz, float)


def seat(t):
    # The rider takes up the roll of the saddle through bent knees.
    roll = .65*sin(t)
    h = 49+.55*cos(2*t)
    p = v(roll,-2,h)
    j = dict(pelvis=p, chest=p+v(-roll*.6,1,15.7), head=p+23*Z,
             face=v(0,1,-.07))
    for side,q in [('L',-1),('R',1)]:
        for name,point in dict(hi=(3*q,0,0), kn=(11*q,8,-10),
                               an=(11.6*q,3,-22), to=(12*q,10,-23),
                               sh=(7.4*q-roll*.6,1,15.5)).items():
            j[name+side] = p+v(*point)
        e = p+(v(-9,4,7) if q<0 else v(11,0,7))
        hand = p+(v(-3,14,8-.55*cos(2*t)) if q<0 else v(14,8,4+sin(t)))
        j['el'+side], j['ha'+side] = e, hand
        j['wr'+side] = hand+2.7*unit(e-hand)
    return j


def limb(m,front,q,t,bob,pose):
    # Four-beat lateral sequence. During support each hoof moves at ground speed.
    phase = (t/tau + (-.25 if front else 0) + (.5 if q<0 else 0))%1
    if pose.gallop:
        phase = (t/tau + (.46 if front else 0) + .07*q)%1
    swing = max(0,(phase-.62)/.38)
    a = pi*swing
    stride = 9-18*phase/.62 if not swing else -9*cos(a)-(9*.38/(pi*.62))*sin(2*a)
    stride *= pose.walk
    root = v(q*5.3,14 if front else -14,36+bob)
    hoof = v(q*5.7,(15 if front else -18)+stride,2+pose.walk*(8 if pose.gallop else 5)*sin(a)**2)
    if front:
        hoof += pose.rear*v(0,-6,10)
    ankle = hoof+v(0,-1.6,3.6)
    # Solve the knee or hock in the sagittal plane, with opposite bends.
    top = root+v(0,-3,-6) if front else root+v(0,3,-8)
    axis = ankle-top
    bend = unit(np.cross(X,axis))*(1 if front else -1)
    mid = (top+ankle)/2+bend*np.sqrt(1 + np.logaddexp(0, (12.7 if front else 11.4)**2-axis@axis/4))
    m.tube('bay',[root,top,top*.6+mid*.4,mid,mid*.87+ankle*.13,
                  ankle*.8+mid*.2,ankle,hoof],[2.25,2.2,2.45,2,1.55,1.27,1.72,1.25],20)
    m.loft('hoof',[(hoof+Z*h+Y*y,X*w,Y*d) for h,y,w,d in
                   [(-2,.6,2.2,3),(-1.6,.6,2.3,3),(.7,-.1,1.85,2.25),(1,-.2,1.4,1.7)]])


def blanket(m,t,b):
    # Fluted cloth over the barrel, split into individual tabs below the piping.
    def point(a,h):
        r = 1+.028*cos(20*a+.2*sin(t))+.035*cos(8*a)
        w,d = np.interp(h,[18,33,40,44,47],[11,10.6,10,8,.1]), np.interp(h,[18,35,41,45,47],[27,26,24,18,.2])
        # Leave room for a lifted knee under the front panels.
        flare = max(0,sin(a))**2 * np.interp(h,[18,25,36],[5,4,0])
        return v((w+.45*flare)*r*cos(a),(d+flare)*sin(a),h+b+.75*cos(4*a)+.42*sin(t+3*a))
    for k in range(40):
        angles = np.linspace(tau*k/40,tau*(k+1)/40,7)
        for i,h in enumerate([18,21,21.6,22.2,26,32,38,41,44,46,47]):
            for l,a in enumerate(angles):
                p = point(a,h)
                m.v.append(p)
                m.t.append((p[0],p[1],h))
                m.d.append(.16*(1-cos(20*a)))
                m.w.append(.1)
                if i and l and (i!=1 or l<6):
                    n = len(m.v)-1
                    m.f.append((n-8,n-7,n,n-1))
                    m.m.append('ink' if i==2 else 'silk')
    # Applique follows the curve of the cloth on both flanks.
    for a in (.94,-.69,pi-.94,pi+.69):
        for da,dh in ((.22,1.65),(.065,6.4)):
            m.loft('ink',[(point(a+(da*u if dh<2 else 0),29+(dh*u if dh>2 else 0))
                           +.38*X*np.sign(cos(a)),(Z*dh if dh<2 else Y*1.55)*(1.01-abs(u)),X*.14)
                          for u in np.linspace(-1,1,15)],8)


def build(pose):
    t = pose.t
    j = seat(t)
    for key in ('chest','head','shL','shR','elL','elR'):
        j[key] += pose.lean*v(0,9,-2) - pose.duck*Z
    j['haR'] += pose.swing*v(-.8,8,6) - pose.fall*v(4,0,5)
    j['wrR'] = j['haR']+2.7*unit(j['elR']-j['haR'])
    m = Mesh()
    m.ref = (Z,X)
    m.line = .14
    b = .55*cos(2*t)
    for q in (-1,1):
        for front in (True,False):
            limb(m,front,q,t,b,pose)
    m.oval('bay',v(0,0,35+b),axes,(9,23,10),32,16)
    blanket(m,t,b)
    m.oval('grip',v(0,-2,46+b),axes,(9,11,2.4),32)
    for q in (-1,1):
        foot = j['anL' if q<0 else 'anR']
        m.tube('grip',[v(q*7,-4,46+b),foot-Z],.7)
        m.tube('brass',[foot+q*X*2+Y*y+Z*h for y,h in
                        [(0,3),(-2,-2),(5,-2),(5,0),(0,3)]],.38)
    # Neck and hood, then the exposed muzzle, cheek pieces, bit and reins.
    poll = v(0,29+sin(2*t),58+b+1.2*cos(2*t))
    poll += pose.nod*v(0,3,-7)
    m.tube('silk',[v(0,15,32+b),v(0,18,42+b),poll-7*Y-6*Z,poll-3*Y,poll],
           [(9,11),(8.6,10),(6,8),(4,5),(3,4)],36,up=X)
    muzzle = poll+10*Y-12*Z
    f = unit(muzzle-poll)
    u = np.cross(X,f)
    def face(h,w=0,d=0):
        return poll+f*h+X*w+u*d
    m.loft(lambda i,a:'silk' if i<4 else 'ink' if i==4 else 'bay',
           [(face(h,0,d),X*w,u*r) for h,w,r,d in
            [(-3,.5,.7,0),(-1,4,4,0),(3,4.6,6,-.7),(6,4.1,5.6,-.6),
             (9,3.4,4,0),(9.7,3.4,3.9,0),(13,3,3.4,0),(16,3.4,3.5,0),(18,2.8,2.4,0),(18.6,.3,.5,0)]],32)
    for q in (-1,1):
        m.tube('bay',[face(-1,2*q),face(-4,2.6*q,1),face(-8,3.6*q,3.8)],[1,1.43,.09])
        m.oval('bay',face(4,4*q,1),axes,(.9,2.3,2.2))
        m.oval('visor',face(4,4.83*q,1),axes,(.39,.92,.75))
        m.oval('star',face(4,5.2*q,1.4),axes,(.15,.22,.18))
        m.oval('visor',face(15,2.9*q,1.3),(X,u,f),(.48,.7,1.15))
        bit = face(13,3.5*q,-2)
        m.tube('grip',[face(-2,3*q,1),face(3,4.7*q,-2),face(7,4*q,-3),bit],.56)
        m.oval('brass',bit,axes,(.55,1,1))
        hand = j["haL"]+q*X*.8
        m.tube('grip',[(1-r)*bit+r*hand+sin(pi*r)*(q*X*11.5-Z*4.2) for r in np.linspace(0,1,20)],.4)
    from scipy.interpolate import CubicSpline
    for i in range(-5,6):
        locks = [v(i*.5,-22,42+b),v(i*.55,-27,41),v(i*.67,-30,36),v(i*.74+sin(t),-32,24),
                       v(i*.72+3*sin(t-.5),-35,13),v(i*.61+4*sin(t-1),-39+2*cos(i),5+.8*i)]
        knots = [0,5,11,23,34,43]
        lengths = np.linspace(0,43,26)
        m.tube('mane',CubicSpline(knots, locks)(lengths),
               np.interp(lengths,knots,[.86,1.5,1.64,1.8,1.35,.09]))
    weapon = len(m.v)
    hand = j['haR']
    tip = hand+v(4,8,-3+5*pose.swing)
    m.tube('grip',[hand-.35*(tip-hand),tip],.86)
    angle = 1.65*pose.swing - 1.35*pose.fall
    ball = tip+v(1,2*sin(t)+10*sin(angle),-10*cos(angle))
    for i in range(10):
        m.oval('helm',tip+(ball-tip)*i/10,axes,(.42,.57,.71),8,4)
    m.oval('helm',ball,axes,(2.6,)*3,20,12)
    r = rider(j)
    offset = len(m.v)
    m.f.extend(tuple(i+offset for i in face) for face in r.f)
    for name in ('v','t','m','d','w'):
        getattr(m,name).extend(getattr(r,name))
    pose.place(m,weapon)
    return m


def joints(z,key):
    if isinstance(key,str):
        return action(*map(int,z[key]))
    return Pose(t=tau*float(key),walk=1)


figure = build
