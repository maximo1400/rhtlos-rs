"""Little John with an HM08 face, swept curls and a forked russet beard."""
from functools import partial
from pathlib import Path
import numpy as np
from woodsman import build as rig, portrait, joints, unit, curve, sin, cos

allow_margin=True
with np.load(Path(__file__).with_name('robin_head.npz')) as data:
    points,faces=data['points'],data['faces']

# Keep the eye sockets fixed while widening the jaw and lifting the cheeks.
x,y,z=points.T.copy()
front=np.clip((y-.75)/1.5,0,1)
points[:,0]*=1+.115*np.clip((-z+.2)/2.7,0,1)
points[:,1]+=.15*np.exp(-((abs(x)-1.55)/.87)**2-((z+1.14)/.67)**2)*front
points[:,2]+=.32*np.exp(-((abs(x)-1.25)/.8)**2-((z+2.48)/.78)**2)*front
points[:,0]*=1+.12*np.exp(-((z+1.42)/.56)**2)*np.clip((y-3.2)/.55,0,1)


def head(m,axes,at):
    start=len(m.v)
    m.v.extend(at(0,0,0)+points@axes)
    m.t.extend(points)
    m.f.extend(map(tuple,start+faces))
    m.m.extend(['portrait']*len(faces))
    m.w.extend([.04]*len(points))
    m.d.extend([0.]*len(points))
    m.line=.026
    def tuft(mat,path,r,gleam=False):
        pts=np.array(curve([at(*p) for p in path],5))
        rad=np.interp(np.linspace(0,len(r)-1,len(pts)),range(len(r)),r)
        m.tube(mat,pts,rad,9)
        if gleam:
            m.tube('copper',pts+rad[:,None]*(axes[1]*.88+axes[2]*.36),rad*.076,5)

    m.oval('root',at(0,-1.36,.41),axes,(3.1,2.95,4.02),32,18)
    m.oval('root',at(0,-.35,2.93),axes,(3.06,3.11,1.56),32,16)
    m.oval('beard',at(0,1.08,-3.54),axes,(3.07,2.58,2.27),30,16)
    m.oval('smile',at(0,3.3,-2.57),axes,(1.26,.34,.4),26,12)
    tuft('ivory',[(-1.09,3.39,-2.39),(-.63,3.6,-2.52),(0,3.64,-2.57),
                  (.64,3.6,-2.52),(1.09,3.39,-2.39)],[.015,.1,.11,.1,.015])
    for q in (-1,1):
        def lock(mat,path,r,gleam=False):
            tuft(mat,[(q*a,b,c) for a,b,c in path],r,gleam)
        for mat,a,b,h,r in [
            ('sclera',1.146,2.475,-.079,(.585,.556,.549)),
            ('iris',1.119,3.018,-.083,(.277,.054,.28)),
            ('eye',1.119,3.061,-.083,(.17,.032,.18)),
            ('white',1.12+q*.08,3.09,-.012,(.045,.025,.05))]:
            m.oval(mat,at(q*a,b,h),axes,r,18,10)
        lock('brow',[(.31,3.36,.39),(.94,3.31,.59+.09*q),(1.52,3.15,.68),
                     (2.08,2.68,.43)],[.08,.235,.18,.02])
        lock('beard',[(2.61,1.04,.8),(2.68,1.44,-1.43),(2.56,1.67,-3.29),
                      (1.84,1.64,-5.19)],[.34,.63,.85,.24])
        lock('root',[(2.64,1.05,1.51),(2.86,1.16,.23),(2.99,1.27,-1.38),
                     (3.33,1.06,-2.69),(3.11,.64,-3.78)],[.12,.44,.47,.38,.014],True)
        lock('russet',[(2.82,.94,-1.72),(2.87,1.43,-2.67),(2.81,1.55,-3.77),
                       (2.27,1.86,-4.6)],[.13,.53,.49,.03],True)
        for i in range(5):
            a=.23+i*.55
            wave=.32*sin(i*2.3+q*.74)
            end=.22*a*a+wave
            b=3.53-.23*a*a
            lock('russet' if i%2 else 'beard',[(a,b,-2.99+.19*a*a),
                 (a+.12,b+.18,-3.91+.19*a*a),(a+.24+wave,b+.07,-5.13+end),
                 (a-.04+wave,b-.27,-5.83+end),(a-.37+wave,b-.22,-5.69+end)],
                 [.37,.62,.49,.21,.014],i%2==0)
        lock('russet',[(-.09,3.66,-1.97),(.77,3.68,-2.01),(1.54,3.34,-2.37),
                       (2.37,2.94,-2.45),(2.96,2.59,-1.91)],
             [.19,.38,.43,.3,.018],True)
        for i in range(5):
            b=1.72-i*.99
            curl=.52*sin(i*2.04+q)
            lock('russet' if i%2 else 'root',[(1.37,b,3.41),(2.72,b-.48,2.39),
                 (3.05+curl*.42,b-1.2,.64-i*.51+curl),(3.62+curl,b-1.85,.11-i*.64+curl),
                 (3.89+curl,b-2.1,.48-i*.61+curl)],[.52,.91,.67,.34,.012],True)
    for i in range(3):
        b=2.33-.54*i
        tuft('russet', [(-2.65,b-.72,1.4),(-2.03,b,2.43),(-.67,b+.21,3.11),
             (1.1,b,3.13+.59*i),(2.48,b-.32,3.43+.53*i),(2.74,b-.72,4.12+.32*i)],
             [.03,.35,.42,.4,.24,.016],True)
    for i in range(6):
        b=2.18-i*.86
        wave=.47*cos(i*2.3)
        tuft('russet' if i%3==0 else 'root',[(-2.95,b-.43,1.17),(-2.3,b,2.57),
             (-.9+wave,b+.19,3.57+wave*.64),(1.28+wave,b-.23,4.09+.48*sin(i)),
             (2.7+wave,b-.84,3.17+wave),(3.17+wave,b-1.13,3.42+wave)],
             [.07,.59,.88,.83,.35,.016],True)


def build(j):
    return rig(j,sculpt=partial(portrait,draw_head=head))


figure=build
