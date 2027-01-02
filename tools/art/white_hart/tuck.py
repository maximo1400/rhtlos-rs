"""White Hart Friar Tuck on the animated habit and mace rig."""
from math import cos, sin, pi, tau
import numpy as np
from base_tuck import Mesh, build as fitted, body, curve, joints, unit


class Friar(Mesh):
    def weapon(self, J):
        if 'ma0' not in J:
            return
        at, rp, _ = body(J)
        X,Y,Z = rp.T
        b,t = J['ma0'],J['ma1']
        self.line = .12
        if 'hung' in J and J['hung'][0] > .5:
            # Carry it on the hip opposite the flask, angled out from the hem.
            t = at(-11.8,1.4,22.3)
            b = t-13.8*Z-2.1*X-5.4*Y
            self.tube('leather',[at(-10.4,1.5,24),t-Z*3.8,t-Z*5.2-X],.66,12)
        d = unit(t-b)
        x = unit(np.cross(d, Y if abs(d@Y)<.9 else X))
        y = np.cross(d,x)
        self.tube('wood',[b,b+d*6,t-d*3],[.83,.75,.91],12)
        self.tube('leather',[b+d*.5,b+d*6],.91,12)
        for p in (b,b+d*6,t-d*5):
            self.tube('brass',[p,p+d*.54],1.03,12)
        self.loft('metal',[(t+d*h,x*w,y*w) for h,w in
                  [(-4.6,.9),(-4.1,1.26),(-3.6,1.97),(-1.3,2.04),(-.51,1.35),(0,.69)]],24)

    def drape(self, rings, up):
        # Long folds from the cincture. Keep the moving leg silhouette,
        # softening the inward turn at the bottom into a flared hem.
        a = np.arange(len(rings[0]))*tau/len(rings[0])
        # Hang the front panel from the belt to the hem, retaining room
        # for raised knees in a long stride or a crouch.
        top, hem = rings[0].copy(), rings[-2].copy()
        front = np.clip(np.sin(a)*2,0,1)
        for i,v in enumerate(rings[:-1]):
            t = i/(len(rings)-2)
            d = v-v.mean(0)
            radial = d-np.outer(d@up,up)
            fold = .043*np.sin(10*a+.5*t)+.023*np.sin(15*a-.6*t)
            delta = -.104*sin(pi*t)+.056*t**5+fold*min(1,4*t)
            span = (top-hem)@up
            h = np.clip(((top-v)@up)/np.maximum(span,1),0,1)
            line = top+(hem-top)*h[:,None]
            weight = front*np.clip((span-6)/10,0,1)
            v += (line-v)*weight[:,None]
            delta += .13*t**2*np.maximum(np.sin(a),0)**6
            v += radial*delta[:,None]
        rings[-1] = .72*rings[-2]+.28*rings[-2].mean(0)+up*1.2

    def loft(self, mat, rings, sides=20, **kw):
        # The sleeve opening is reshaped by the rig using its 24 vertex rings.
        if mat in ('habit','mantle','hood','hand','metal','leather','toe','rope','wood'):
            sides *= 2
        if mat == 'mantle':
            kw['paint'] = lambda i,a: 'edging' if i == 2 else 'mantle'
        if mat == 'sleeve':
            kw['paint'] = lambda i,a: 'welt' if i == 7 else 'sleeve'
        if mat == 'metal':
            kw['shape'] = lambda i,a: 1+.24*cos(6*a)
            kw['paint'] = lambda i,a: 'brass' if i == 2 else 'metal'
        super().loft(mat, rings, sides, **kw)


def flask(m, J):
    at, rp, _ = body(J)
    x,y,z = rp.T
    out = .8*x+.6*y
    side = .6*x-.8*y
    p = at(9.7,7.9,18.3)
    m.line = .1
    m.tube('leather',[at(8.1,6.3,23.2),p+z*3.7,p+z*2.2],.44,12)
    m.oval('oak',p,(side,out,z),(2.48,1.75,2.7),24,12)
    m.tube('leather',[p+z*2,p+z*3.52],[1.14,.76],16)
    m.tube('brass',[p+z*3,p+z*3.42],1.06,16)
    for h in (-1,1):
        m.tube('brass',[p+z*h+2.33*side*cos(a)+1.68*out*sin(a)
                        for a in np.linspace(0,tau,25)],.16,8)
    for a in (.6,1.55,2.5):
        m.tube('leather',[p+z*2.7*sin(t)+(2.5*side*cos(a)+1.8*out*sin(a))*cos(t)
                          for t in np.linspace(-1.38,1.38,13)],.12,8)


def fit_habit(m, J):
    # Lower the cincture with the adjoining cloth and accessories. Shape
    # the chest and pendant together so the cross sits on the wool.
    at, rp, rc = body(J)
    _,Y,Z = rc.T
    waist = at(0,0,26)
    ids = sorted({i for face,mat in zip(m.f,m.m)
                  if mat in ('habit','hood','mantle','robe','lining','dark','cross','rope','edging')
                  for i in face})
    v = np.array(m.v)[ids]
    height = (v-waist)@rp[:,2]
    w = np.clip((height+12)/10,0,1)*np.clip((9-height)/7,0,1)
    forward = np.clip(((v-waist)@rp[:,1])/9,0,1)
    v -= ((3.25+1.65*forward)*w)[:,None]*rp[:,2]
    # Ease the change in depth at the belt without pinching the waist.
    v -= (1.9*w*forward)[:,None]*rp[:,1]
    r = v-J['chest']
    high = np.clip((r@Z+11)/8,0,1)
    front = np.clip((r@Y-1)/7,0,1)
    v -= (2.9*high*front)[:,None]*Y
    drop = np.clip((r@Z+2)/5,0,1)*(.92+1.12*front)
    for i,p in zip(ids,v-drop[:,None]*Z):
        m.v[i] = p


def portrait(m,J,draw_head=None):
    at, _, rc = body(J)
    X,Y,Z = rc.T
    m.m = ['robe' if mat == 'panel' else mat for mat in m.m]
    # Two flax strands over the core follow its changing waistline.
    m.line = .04
    for sign in (-1,1):
        pts = []
        for a in np.linspace(0,tau,193):
            depth = .54*sign*cos(26*a)
            height = 26.5-.4*sin(a)**2+1.3*max(0,sin(a))**2+.54*sign*sin(26*a)
            pts.append(at((10.65+depth)*cos(a),.75+(9.85+depth)*sin(a),height))
        m.tube('rope',pts,.32,6,up=Z)
    fit_habit(m, J)
    flask(m,J)
    h = J['head']
    if draw_head is not None:
        # Lift along the chest axis so turning the head cannot swing the neck.
        h = h + 1.14*Z
        collar = {i for face,mat in zip(m.f,m.m)
                  if mat in ('mantle','hood','edging','lining','habit','robe','dark')
                  for i in face}
        for i in collar:
            v = m.v[i]-J['chest']
            weight = np.clip((v@Z+1.5)/4,0,1)*np.clip((8-abs(v@X))/4,0,1)
            m.v[i] -= Z*weight*(.42+.52*np.clip((v@Y+1)/4,0,1))
    f,u = unit(J['hdf']-h),unit(J['hdu']-h)
    x = unit(np.cross(f,u))
    u = np.cross(x,f)
    f,u = f*cos(.145)+u*sin(.145),u*cos(.145)-f*sin(.145)
    h = h+u*.74+f*.66
    ax = x,f,u
    def at_head(a,b,c):
        return h+x*a+f*b+u*c
    def stroke(mat,pts,r):
        m.tube(mat,curve([at_head(*p) for p in pts],4),curve(r,4),10)
    m.ref = (u,x)
    m.line = .11
    if draw_head is not None:
        m.line = .042
        m.loft('throat',[(at(0,-1.5,31.5),X*2.74,Y*2.53),
                         (at(0,-1.28,34.6),X*2.58,Y*2.79),
                         (at_head(0,-.46,-4.92),x*2.32,f*2.32),
                         (at_head(0,-.46,-3.65),x*2.09,f*2.09),
                         (at_head(0,-.36,-1.6),x*2.24,f*2.15)],32)
        return draw_head(m,ax,at_head)
    m.loft('throat',[(at(0,-1,33.1),X*4.8,Y*5.8),(at(0,-1,35),X*3.55,Y*4.5),
                     (at_head(0,0,-2.7),x*2.75,f*2.8),(h,x*2.55,f*2.5)],28)
    cheeks = [(-4.15,1,1.62,1.96),(-3.58,.77,3.1,3.07),(-2.08,.4,3.47,3.58),
              (-.76,.08,3.45,3.77),(.58,0,3.37,3.62),(1.99,-.18,3.16,3.35),
              (3.08,-.25,2.52,2.77),(3.85,-.28,1.43,1.73),(4.12,-.28,.28,.32)]
    m.loft('complexion',[(at_head(0,b,c),x*w,f*d) for c,b,w,d in curve(np.array(cheeks),3)],36)
    m.line = .055
    # A bald crown framed by curls behind the ears.
    for i,a in enumerate(np.linspace(pi-.61,tau+.61,19)[:-1]):
        if sin(a) > .59:
            continue
        dx,dy = cos(a),sin(a)
        stroke('hair' if i%3 else 'lock',
               [(2.91*dx,3.04*dy,2.01),(3.38*dx,3.64*dy,1.26+.2*sin(7*a)),
                (3.75*dx+.3*dy,3.87*dy,-.12),(3.58*dx+.66*dy,3.64*dy,-.95)],
               [.21,.63,.65,.12])
    for s in (-1,1):
        m.oval('blush',at_head(s*3.53,.55,-.63),ax,(.63,.73,1.13),14,8)
        m.oval('complexion',at_head(s*2.08,2.8,-1.04),ax,(.93,.54,.72),18,8)
        stroke('brow',[(s*.42,3.72,.74),(s*1.33,3.52,.92),(s*2.37,2.68,.71)],
               [.15,.32,.08])
        m.oval('sclera',at_head(s*1.33,3.39,.15),ax,(.56,.2,.23),16,8)
        m.oval('eye',at_head(s*1.23,3.59,.2),ax,(.25,.15,.23),12,6)
        stroke('brow',[(s*.68,3.65,.2),(s*1.43,3.55,.45),(s*2.04,3.03,.21)],
               [.04,.11,.03])
    m.oval('bridge',at_head(0,3.59,-.12),ax,(.59,.62,1.12),18,8)
    m.oval('cheek',at_head(0,3.94,-.73),ax,(.74,.63,.58),20,10)
    m.oval('complexion',at_head(0,3,-2.94),ax,(1.93,.99,1.03),20,10)
    stroke('smile',[(-1.32,3.74,-1.93),(-.6,3.99,-2.03),(0,4.05,-2.01),
                    (.66,3.99,-2.04),(1.32,3.74,-1.88)],[.04,.13,.15,.13,.04])


def build(J):
    return fitted(J,Friar,portrait)


figure = build
