"""Friar Tuck with a fitted HM08 face and chestnut tonsure."""
from functools import partial
from pathlib import Path
import numpy as np
from habit import Friar, fitted, portrait, joints, unit, curve, sin, cos, pi, tau

allow_margin=True
with np.load(Path(__file__).with_name('tuck_head.npz')) as data:
    points,faces=data['points'],data['faces']
x,y,z=points[faces].mean(1).T
lip=(abs(x)<1.19)&(y>3.22)&(abs(z+2.32-.23*x*x)<.14*(1-(x/1.24)**2))
materials=np.where(lip,'mouth','portrait').tolist()


def head(m,axes,at):
    base=len(m.v)
    m.v.extend(at(0,0,0)+points@axes)
    m.t.extend(points)
    m.f.extend(map(tuple,base+faces))
    m.m.extend(materials)
    m.w.extend([.04]*len(points))
    m.d.extend([0.]*len(points))
    m.line=.023

    def stroke(mat,path,radii):
        pts=curve([at(*p) for p in path],5)
        radii=np.interp(np.linspace(0,len(radii)-1,len(pts)),range(len(radii)),radii)
        m.tube(mat,pts,radii,8)

    m.oval('mouth',at(0,3.19,-2.29),axes,(1.09,.3,.22),24,10)
    for q in (-1,1):
        for mat,a,b,h,r in [
            ('sclera',1.25,2.575,-.026,(.61,.55,.46)),
            ('iris',1.21,3.109,0.0,(.274,.047,.23)),
            ('eye',1.21,3.148,0.0,(.15,.04,.158)),
            ('white',1.21+q*.07,3.182,.08,(.051,.022,.052))]:
            m.oval(mat,at(q*a,b,h),axes,r,20,12)
        stroke('brow',[(q*.4,3.42,.61),(q*1.03,3.43,.81+.06*q),
                       (q*1.68,3.27,.76),(q*2.29,2.84,.47)],[.035,.183,.154,.017])
    # Vary the curl heights along the sides and back, leaving the crown open.
    for i,a in enumerate(np.linspace(pi-.47,tau+.47,22)):
        dx,dy=cos(a),sin(a)
        h=.22*sin(4*a)+.2*cos(9*a)
        if dy<.12:
            stroke('hair',[(2.77*dx,3.09*dy,1.13),(3.31*dx,3.68*dy,.57),
                           (3.53*dx+.22*dy,3.97*dy-.32,-.41+h),
                           (3.34*dx+.48*dy,3.71*dy-.63,-.89+h)],
                   [.15,.55,.47,.032])
        stroke('lock' if i%5==1 else 'hair',
               [(2.64*dx,2.96*dy,2.02+h),(3.19*dx,3.32*dy,1.43+h),
                (3.59*dx,3.77*dy,.82+h),(3.79*dx+.38*dy,4.08*dy-.46,.16+1.5*h),
                (3.68*dx+.74*dy,4.16*dy-.76,.52+h)],
               [.065,.49,.56,.34,.012])


def build(j):
    return fitted(j,Friar,partial(portrait,draw_head=head))


figure=build
