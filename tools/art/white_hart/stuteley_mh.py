"""Stuteley's fitted HM08 face, swept hair and pointed beard."""
from pathlib import Path
import numpy as np
from outlaw import Outlaw, fitted, joints, unit, sin, cos, tau

allow_margin=True
with np.load(Path(__file__).with_name('stuteley_head.npz')) as data:
    points,faces=data['points'],data['faces']


class Craftsman(Outlaw):
    def draw_head(self,ax,at):
        start=len(self.v)
        self.v.extend(at(0,0,0)+points@ax)
        self.t.extend(points)
        self.f.extend(map(tuple,start+faces))
        self.m.extend(['portrait']*len(faces))
        self.w.extend([.04]*len(points))
        self.d.extend([0.]*len(points))
        self.line=.03

        def strand(mat,path,radii):
            # Round the bends while retaining the fine tips of each lock.
            v=np.array([(*at(*p),r) for p,r in zip(path,radii,strict=True)])
            for _ in range(2):
                a,b=v[:-1],v[1:]
                v=np.vstack((v[0],np.stack((.75*a+.25*b,.25*a+.75*b),1).reshape(-1,4),v[-1]))
            self.tube(mat,v[:,:3],v[:,3],8)

        self.oval('beard',at(0,2.21,-3.57),ax,(1.61,1.19,1.16),30,14)
        self.oval('smile',at(0,3.19,-2.55),ax,(1.07,.27,.17),24,10)
        for i in range(-4,5):
            a=.337*i
            b=3.36-.24*a*a
            strand('copper' if i%3==1 else 'beard',
                   [(a*.72,b,-2.78),(a,b+.13,-3.36),(a*.92,b,-4.09),
                    (a*.39+.18,b-.04,-5.16+.55*abs(a)+.13*sin(4*i))],[.04,.33,.32,.012])
        for q in (-1,1):
            for mat,a,b,h,r in [
                ('sclera',1.15,2.47,-.02,(.58,.55,.51)),
                ('iris',1.12,3.002,-.015,(.262,.053,.25)),
                ('eye',1.12,3.044,-.015,(.157,.04,.169)),
                ('white',1.12+q*.08,3.079,.053,(.045,.026,.05))]:
                self.oval(mat,at(q*a,b,h),ax,r,18,10)
            strand('brow',[(q*.31,3.43,.39),(q*.92,3.41,.62+.12*q),
                           (q*1.53,3.22,.81),(q*2.24,2.66,.46)],[.051,.227,.18,.017])
            strand('beard',[(-q*.08,3.56,-1.98),(q*.67,3.53,-2.1),
                            (q*1.48,3.07,-2.41),(q*2.07,2.65,-2.13)],
                   [.124,.32,.29,.014])
            strand('root',[(q*2.72,1.43,1.66),(q*2.78,1.34,.61),
                           (q*2.79,1.32,-.26),(q*2.55,1.31,-.87)],
                   [.18,.44,.28,.015])
            for i in range(7):
                b=1.71-i*.61
                h=.29*sin(i*2.34+q)-.11*i
                strand('copper' if i%3==1 else 'root',
                       [(q*2.12,b,2.37+h),(q*2.81,b-.24,1.91+h),
                        (q*3.22,b-.53,1.14+h),(q*(4.02+h),b-1.69,.81+h),
                        (q*(4.22+h),b-2.28,1.53+h+.36*cos(i*2.41))],[.06,.66,.64,.39,.012])
        for i,a in enumerate(np.linspace(2.7,tau+.44,21)):
            x,y=cos(a),sin(a)
            h=.37*sin(5*a)
            strand('root' if i%4 else 'copper',
                   [(x*2.11,y*2.4,2.8+h),(x*2.92,y*3.17,1.95+h),
                    (x*3.37,y*3.46-.53,.73+h),(x*3.6,y*3.52-1,-.63+h),
                    (x*4.2,y*3.45-1.55,-.24+h)],[.041,.69,.78,.53,.014])


def build(j):
    return fitted(j,Craftsman)


figure=build
