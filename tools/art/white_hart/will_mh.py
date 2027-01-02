"""Will Scarlet, fitted to the White Hart young adult HM08 mesh."""
from pathlib import Path
import numpy as np
import scarlet
from scarlet import joints, unit, lerp, tau, sin, cos, curve

allow_margin=True
with np.load(Path(__file__).with_name('robin_head.npz')) as data:
    points,faces=data['points'],data['faces']

# Pin the eye sockets, taper the jaw and lift one corner of the mouth.
x,y,z=points.T.copy()
corners=np.exp(-((z+2.42)/.62)**2-((abs(x)-1.3)/.79)**2)*np.clip(y-1.52,0,1)
points[:,2]-=(.092+.045*np.sign(x))*corners
points[:,0]-=.13*np.sign(x)*corners
points[:,0]*=1-.105*np.clip((-z-1.3)/2.8,0,1)
points[:,1]-=.105*np.exp(-((z+1.55)/.55)**2)*np.clip(y-3,0,1)
points[:,2]+=.17*np.clip((-z-2.9)/1.4,0,1)
neck=np.clip((-z-2.65)/1.75,0,1)*np.clip((1.65-y)/1.2,0,1)
points[:,0]*=1-.27*neck
points[:,1]+=(-.48-y)*.35*neck


def portrait(m):
    c,f,u=m.hq
    x=unit(np.cross(f,u))
    axes=(x,f,u)
    def at(a,b,h):
        return c+x*a+f*b+u*h
    def strand(mat,path,radii,n=4):
        path=curve([at(*p) for p in path],n)
        r=np.interp(np.linspace(0,len(radii)-1,len(path)),range(len(radii)),radii)
        m.tube(mat,path,r,6)
    base=len(m.v)
    m.v.extend(c+points@axes)
    m.t.extend(points)
    m.f.extend(map(tuple,base+faces))
    m.m.extend(['portrait']*len(faces))
    m.w.extend([.04]*len(points))
    m.d.extend([0.]*len(points))
    old=m.line
    m.line=.03
    for q in (-1,1):
        for mat,a,b,h,r in [
            ('sclera',1.146,2.475,-.079,(.585,.556,.549)),
            ('iris',1.119,3.018,-.083,(.289,.054,.282)),
            ('eye',1.119,3.061,-.083,(.18,.032,.19)),
            ('white',1.12+q*.08,3.09,-.012,(.047,.025,.05))]:
            m.oval(mat,at(q*a,b,h),axes,r,10,7)
        lift=.13 if q<0 else 0.
        strand('brow',[(q*.39,3.36,.40),(q*.99,3.34,.56+lift),
                       (q*1.54,3.17,.64+lift),(q*2.13,2.7,.46)],[.03,.16,.13,.014])
        strand('lipline',[(0,3.49,-2.68),(q*.32,3.41,-2.67),(q*.72,3.25,-2.59),
                          (q*1.18,3.02,-2.49+lift*.84)],[.044,.061,.053,.015])
    # The hairline rises from the nape to the temples.
    m.oval('root',at(0,-1.37,.25),axes,(3,2.55,3.88),20,12)
    m.oval('root',at(0,-.18,2.84),axes,(3.12,3.34,1.66),20,10)
    # Build overlapping swept curls with a warm ridge along each turn.
    def curl(path,r,light=False):
        p=curve([at(*v) for v in path],5)
        w=np.interp(np.linspace(0,len(r)-1,len(p)),range(len(r)),r)
        m.tube('curl' if light else 'hair',p,w,7)
        rim=[v+unit(v-c-1.35*u)*a*.93 for v,a in zip(p,w)]
        m.tube('lock',rim,w*.13,4)
    for sign in (-1,1):
        def sweep(path,r,light=False):
            curl([(sign*a,b,h) for a,b,h in path],r,light)
        sweep([(1.2,1.4,3.2),(2.5,1.9,2.45),(2.98,1.49,1.18),
               (2.82,1.2,.19),(2.88,1.33,-.37)],[.4,.74,.56,.29,.01])
        sweep([(1.65,1.86,3.04),(2.61,2.06,2.24),(3.58,.85,1.06),
               (3.95,-.37,1.04),(3.71,-1.2,1.82)],[.3,.6,.67,.37,.018],True)
        sweep([(1.55,.43,4.04),(2.63,1.01,3.36),(3.34,.72,2.62),
               (3.87,-.39,2.41),(3.87,-1.34,2.99),(3.53,-1.35,3.32)],
              [.39,.87,.65,.53,.2,.018])
        for i in range(6):
            a=i*.25
            b=3.1*cos(a)
            d=-.89-2.2*sin(a)
            h=-1.91-.51*sin(a)+.37*sin(i*4.2+sign)
            sweep([(b*.7,d,2.26),(b,d+.2,1.11),(b+.23,d-.43,.21),
                   (b+.05,d-.48,h+.75),(b+.44,d-1.29,h),
                   (b+.61,d-1.94,h+.4),(b+.38,d-2.05,h+.85)],
                  [.4,.65,.73,.67,.4,.18,.016],i%3==1)
        sweep([(1.37,-.62,3.88),(2.58,-1.04,3.14),(3.18,-1.53,1.83),
               (3.38,-2.75,1.26),(3.07,-3.51,1.63),(2.94,-3.42,2.22)],
              [.4,.83,.72,.48,.23,.015],True)
    curl([(-2,.1,3.36),(-1.3,1.27,4.02),(.08,1.87,4.28),(1.19,2.42,3.45),
          (2.62,2.35,2.97),(3.22,1.83,3.46),(2.92,1.56,3.77)],
         [.51,.88,.89,.77,.53,.23,.01],True)
    curl([(-2.37,.16,2.96),(-1.87,2.18,3.76),(-.7,3.02,3.54),
          (.47,3.44,2.35),(1.38,3.08,2.17),(1.81,2.94,2.94)],
         [.18,.65,.78,.5,.29,.012])
    curl([(-1.51,1.31,3.15),(-1.98,2.47,2.51),(-2.74,2.55,1.96),
          (-3.48,1.53,2.19),(-3.61,.98,2.77)], [.41,.61,.44,.27,.015],True)
    curl([(-.23,2.64,3.97),(.89,2.93,3.57),(1.42,3.41,2.59),
          (2.16,2.98,2.09),(2.67,2.6,2.22),(2.73,2.42,2.66)],
         [.21,.57,.5,.28,.16,.014],True)
    curl([(-1.69,.3,3.74),(-.62,-.07,4.48),(.64,-1.04,4.64),
          (1.35,-1.43,4.11),(1.87,-1.4,4.27)], [.4,.67,.54,.29,.015])
    for k in range(5):
        t=k*.55-1.1
        curl([(-2.2,-1.73,2.65+t),(-1.44,-2.92,2.51+t),
              (.13,-3.57,2.07+t),(.86,-3.82,1.12+t),
              (1.94,-3.36,.89+t),(2.56,-2.78,1.46+t)],
             [.23,.61,.6,.39,.17,.015],k%3==1)
    curl([(-1.05,.11,4.03),(.39,-1.27,4.23),(1.18,-2.25,3.62),
          (2.28,-1.94,3.26),(2.69,-1.15,3.76)],
         [.47,.59,.65,.31,.012],True)
    m.line=old


class Scarlet(scarlet.Scarlet):
    def shield_trim(self,pt,right,down,inward):
        super().shield_trim(pt,right,down,inward)
        # A pair of gilt rails follows the taper, inside the leather rim.
        for q in (-1,1):
            edge=[(0,-14.6),(5.4,-14.6),(8.12,-12),(8.61,1),(7.7,4.4),
                  (4,10),(0,14.2)]
            for offset,r,mat in [(0,.15,'gold'),(.48,.085,'motif')]:
                path=[pt(q*max(0,a-offset),b,-.28) for a,b in edge]
                self.tube(mat,path,r,6,up=inward)
        for a,b,r in [(4,-9.5,1.28),(-4.75,0,1.25),(1.97,8.15,.92)]:
            ring=[pt(a+1.56*r*cos(t),b+1.56*r*sin(t),-.48) for t in np.linspace(0,tau,29)]
            self.tube('gold',ring,.105,6,up=inward)


def flail(m,j):
    ball,end=j['ball'],j['end']
    d=unit(ball-end)
    x=m.frame(d)
    y=np.cross(d,x)
    span=max(1.,np.linalg.norm(ball-end)-2.05)
    for i in range(9):
        center=end+d*span*(i+.5)/9
        side=x if i%2 else y
        link=[center+d*(span/18+.33)*cos(t)+side*.51*sin(t) for t in np.linspace(0,tau,23)]
        m.tube('chain',link,.20,6,up=np.cross(d,side))
    m.oval('iron',ball,(x,y,d),(2.38,)*3,21,14)
    for h in (-.38,.38):
        m.tube('metal',[ball+d*h+2.36*(x*cos(a)+y*sin(a)) for a in np.linspace(0,tau,37)],.12,6,up=d)
    for i in range(11):
        a=tau*i/10
        v=unit(x*cos(a)+y*sin(a)+d*(.56 if i%2 else -.56)) if i<10 else d
        m.tube('metal',[ball+v*2.14,ball+v*2.51],[.79,.69],9)
        m.tube('spike',[ball+v*2.48,ball+v*2.86,ball+v*4.01],[.64,.44,.012],8)


def build(j):
    return scarlet.build(j,portrait,Scarlet,flail)


figure=build
