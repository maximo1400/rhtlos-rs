"""White Hart Will Scarlet. All equipment uses the fitted hand and shield tracks."""
import numpy as np
from base_will import Mesh, figure as rig, joints, unit, lerp, tau, sin, cos
from hart_robin import sculpt_face, curve


class Scarlet(Mesh):
    density = 3

    def shield_trim(self, pt, right, down, inward):
        # Keep the red rim uninterrupted. Brass studs sit within the binding.
        for sign in (-1, 1):
            for x, y in [(7.8,-13.5),(8.55,-5),(8.9,1),(6.64,7.1),(2.28,12.16)]:
                self.oval('gold',pt(sign*x,y,-.22),(right,down,-inward),(.42,.42,.28),6,3)


def head(m,j,x,y,z,portrait=None):
    chest = j['chest']
    up = unit(z + np.array([0,0,.8])) if z[2] > .3 else z
    if not j['special'][2]:
        up = np.array([0.,0.,1.])
        y = np.array([0.,1.,0.])
    side = unit(np.cross(y,up))
    front = np.cross(up,side)
    center = j['head'] + up*(.3+1.94*max(0,z[2])) - front*.12
    gaze = unit(front + .21*up)
    m.hq = center,gaze,np.cross(side,gaze)
    # Lower the front opening and the straps together, keeping the shoulder caps.
    verts = sorted({i for f,mat in zip(m.f,m.m)
                    if mat in ('tunic','sleeve','leather','wood') and f[0]<m.at['upL']
                    for i in f})
    pts = np.array(m.v)[verts]
    a,b,h = np.array([x,y,z]) @ (pts-chest).T
    drop = np.clip((h+4)/8,0,1)*np.clip(1-abs(a)/7,0,1)*(2.26+1.74*np.clip(b/3,0,1))
    for i,point in zip(verts,pts-drop[:,None]*z):
        m.v[i] = point
    base = chest + y*1.52 + z*.2
    top = center - up*2.34 - front*.53
    rings = [(lerp(base,top,t)-y*.3*sin(t*tau/2),x*w,y*d)
             for t,w,d in [(0,3.15,3.25),(.16,2.65,2.86),(.34,2.19,2.26),
                           (.6,1.92,1.86),(.8,1.86,1.91),(1,2.1,2.18)]]
    m.loft('throat',rings,14,dark=lambda t,a:.44*t*t)
    if portrait:
        portrait(m)
    else:
        start = len(m.v)
        sculpt_face(m)
        # Narrow lower jaw and a shorter, swept crop.
        for i in range(start,len(m.v)):
            v = m.v[i]-center
            m.v[i] -= side*v.dot(side)*.13*np.clip(-v.dot(up)/4,0,1)
        m.oval('hair',center+up*2.04,(side,front,up),(3.54,3.87,2.69),18,8)
        for i in range(11):
            a = tau*i/11
            out = side*cos(a)+front*sin(a)
            h = 1.15*sin(3*a+.5)
            points = [center+up*4.05+out*.8,center+up*(3.9+.42*h)+out*2.26,
                      center+up*(2.64+h*.58)+out*3.5-side*.65,
                      center+up*(1.74+h*.56)+out*3.78-side*1.07]
            m.tube('lock' if i%3 else 'hair',curve(points,3),
                   [.55,.76,.89,.98,.95,.86,.65,.47,.29,.04],8)
    for sign in (-1,1):
        def at(a,b,c):
            return chest+x*sign*a+y*b+z*c
        m.tube('linen',curve([at(2.7,.5,3.86),at(2.76,3,3.23),
                              at(1.82,4.38,1.93),at(0,5.3,.38)],3),.49,8)
        m.tube('bracer',curve([at(4.3,-2,3.12),at(5.58,.25,3.02),
                               at(5.87,3.48,1.08),at(3.4,4.71,-1.35)],3),
               [.35,.64,.83,.95,1.05,1.15,1.13,.92,.71,.36],10)
        for level in (0,2.25,4.5):
            m.oval('gold',at(1.72,5.42,-level-1.5),(x,y,z),(.4,.27,.39),6,3)
            m.tube('band',[at(1.7,5.29,-level-1.5),at(0,5.34,-level-2.45)],.23,6)


def sleeves(m,j,x,y,z):
    # The sleeve crown extends into the bodice. Its lower rings turn with the
    # upper arm and meet the existing brass band just above the elbow.
    for arm,sign in [('L',-1),('R',1)]:
        shoulder = j['sh'+arm] + .55*sign*x + .9*z
        axis = unit(j['el'+arm]-shoulder)
        across = m.frame(axis)
        along = np.cross(axis,across)
        rings = []
        for t,r,inset in [(-2.36,.36,1.72),(-2.14,1.36,1.39),(-1.62,2.23,1.06),
                           (-.81,2.86,.77),(.21,3.1,.48),(1.34,3.13,.21),
                           (2.6,2.93,.08),(4.35,2.76,0),(5.72,2.69,0),
                           (6.32,2.79,0),(6.9,2.53,0)]:
            center = shoulder + axis*t - sign*x*inset
            rings.append((center,across*r,along*r))
        m.loft('sleeve',rings,16,
               shape=lambda i,a:1+.043*sin(5*a+.32*i)*min(i/5,1),
               paint=lambda i,a:'tunic' if i<5 else 'sleeve',
               dark=lambda t,a:.31*t+.09*sin(5*a+t*3))


def flail(m,j):
    end,ball = j['end'],j['ball']
    axis = unit(ball-end)
    u = m.frame(axis)
    v = np.cross(axis,u)
    # Alternate the planes of the forged links from eyelet to iron head.
    for i in range(9):
        p = lerp(end,ball,(i+.5)*.098)
        side = u if i%2 else v
        path = [p+axis*.99*cos(t)+side*.52*sin(t) for t in np.linspace(0,tau,13)]
        m.tube('chain',path,.23,5,up=np.cross(axis,side))
    m.oval('metal',ball,(u,v,axis),(2.38,2.38,2.38),16,8)
    for i in range(10):
        a = tau*i/10
        d = unit(u*cos(a)+v*sin(a)+axis*(.56 if i%2 else -.56))
        m.tube('spike',[ball+2*d,ball+2.43*d,ball+3.94*d],[.73,.66,.035],7)
    m.tube('spike',[ball+axis*2,ball+axis*4],[.86,.04],8)


def build(j, portrait=None, mesh=Scarlet, weapon=flail):
    if j['special'][1]:
        return rig(j)
    m = rig(j,mesh)
    # Keep the fitted grip, handle and shield, replacing the old head and chain.
    keep = [(f,mat) for f,mat in zip(m.f,m.m)
            if not m.at['head'] <= f[0] < m.at['rest']
            and not (mat == 'sleeve' and f[0] >= m.at['upL'])
            and mat not in ('chain','skin') and not (mat=='metal' and np.linalg.norm(m.v[f[0]]-j['ball'])<5)]
    m.f,m.m = map(list,zip(*keep))
    z = unit(j['chest']-j['pelvis'])
    y = unit(np.cross(z,j['shR']-j['shL']))
    x = np.cross(y,z)
    m.line = .18
    head(m,j,x,y,z,portrait)
    sleeves(m,j,x,y,z)
    for arm in ('L','R'):
        elbow,wrist = j['el'+arm],j['wr'+arm]
        for t in (.45,.71,.87):
            r = 2.05-.42*t
            m.tube('band',[lerp(elbow,wrist,t-.04),lerp(elbow,wrist,t+.04)],[r+.13,r+.08],12)
        for t in (.48,.84):
            m.oval('gold',lerp(elbow,wrist,t)+1.79*y,(x,y,z),(.33,.29,.31),6,3)
    if 'flail' in m.at:
        weapon(m,j)
    return m


figure = build
