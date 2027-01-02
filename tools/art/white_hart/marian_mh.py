"""Lady Marian with a fitted HM08 face and swept dark hair."""
from pathlib import Path
from functools import partial
import numpy as np
from velvet import Velvet, rig, portrait, joints, up, unit, lerp, sin, cos, tau

allow_margin=True
with np.load(Path(__file__).with_name('marian_head.npz')) as data:
    points,faces=data['points'],data['faces']
# Shape the lower face without moving the neck seam or hairline.
x,y,z=points.T.copy()
front=np.clip((y-.3)/1.8,0,1)
jaw=np.clip((-z+.36)/3.6,0,1)*front
points[:,0]*=1-.125*jaw
points[:,2]+=.045*jaw
points[:,1]-=.14*np.exp(-(x/1.24)**2-((z+1.95)/.78)**2)*front
points[:,0]*=1-.16*np.exp(-((z+1.23)/.43)**2)*np.clip((y-3.05)/.37,0,1)
# Open the lids around the pupil and raise the corners of the mouth.
eye=np.exp(-((abs(x)-1.07)/.69)**4-((z+.1)/.47)**2)*front
points[:,2]+=(z+.112)*.32*eye
points[:,2]+=.124*np.exp(-((abs(x)-.92)/.52)**2-((z+1.98)/.56)**2)*front
x,y,z=points[faces].mean(1).T
lip=(abs(x)<.91)&(y>2.92)&(abs(z+2.165-.275*x*x)<.199*(1-(x/.96)**2))
materials=np.where(lip,'mouth','portrait').tolist()


def head(m,axes,at,chest,neck,x,y,z):
    side,f,u=axes
    start=len(m.v)
    m.v.extend(at(0,0,0)+points@axes)
    m.f.extend(map(tuple,faces+start))
    m.t.extend(points)
    m.d.extend([0.]*len(points))
    m.w.extend([.04]*len(points))
    m.m.extend(materials)
    old=m.line
    m.line=.035
    # Back the parted lips so the dark hair behind the face cannot show through.
    m.oval('mouth',at(0,2.81,-2.06),axes,(.88,.19,.24),24,10)
    def stroke(mat,path,r):
        path=up(path,5)
        widths=np.interp(np.linspace(0,len(r)-1,len(path)),range(len(r)),r)
        m.tube(mat,path,widths,5,u)
    m.oval('hair',at(0,-1.35,.6),axes,(3.15,3.07,4.01),36,20)
    m.oval('hair',at(0,.1,2.91),axes,(2.9,2.76,1.73),32,18)
    for q in (-1,1):
        def line(mat,pts,r):
            stroke(mat,[at(q*a,b,h) for a,b,h in pts],r)
        for mat,a,b,h,r in [
            ('sclera',1.072,2.34,-.096,(.59,.55,.55)),
            ('iris',1.05,2.893,-.09,(.269,.055,.28)),
            ('eye',1.05,2.931,-.09,(.138,.039,.151)),
            ('white',1.05+q*.07,2.971,-.01,(.044,.023,.05))]:
            m.oval(mat,at(q*a,b,h),axes,r,24,14)
        line('lash',[(.48,2.96,-.09),(.87,2.95,.098),(1.28,2.91,.115),
                     (1.61,2.8,.066),(1.8,2.64,.15)],[.008,.045,.059,.047,.005])
        line('hair',[(.43,3.32,.49),(.86,3.28,.65),(1.42,3.09,.81),
                     (1.77,2.8,.71),(2,2.5,.54)],[.02,.104,.111,.079,.012])
        # Gather the swept locks at the temple, leaving the eye and earring clear.
        for k in range(4):
            d=k*.61
            end=chest+x*q*(3.43+.52*k)+y*(3.94-1.55*k)-z*(6.45-1.3*k)
            path=[at(-.71,1.83-d,4.03),at(q*1.2,2.48-d,3.61),
                  at(q*2.65,1.97-d,2.39),at(q*3.21,.69-1.37*d,1.27),
                  at(q*(3.41+.22*sin(k)),.04-1.49*d,-.24),
                  at(q*3.22,.36-1.42*d,-1.72),neck+x*q*3.63+y*(2.03-1.48*k),
                  lerp(neck,end,.66)+x*q*1.75+y*1.05,end,end-x*q*.69+f*.54+u*.41]
            wave=up(path,5)
            r=np.interp(np.linspace(0,9,len(wave)),range(10),[.53,.78,.79,.69,.54,.75,.92,.85,.4,.015])
            m.tube('hair',wave,r,8,side)
            m.tube('wave',wave+(side*q*.57+f*.77)*r[:,None],r*.16,4,side)
        line('gold',[(2.78,.68,-.86),(2.95,.85,-1.35),(2.95,.92,-1.77)],[.09,.054,.084])
        m.oval('gold',at(q*2.95,.94,-1.81),axes,(.21,.18,.36),15,8)
    stroke('hair',[at(*v) for v in [(-.7,2.04,3.97),(.38,2.66,3.06),
           (1.78,2.71,2.43),(2.79,1.97,1.31),(3.05,1.3,.67)]],[.48,.65,.55,.33,.015])
    m.line=old


def build(j):
    return rig(j,mesh_type=Velvet,sculpt=partial(portrait,draw_head=head))


figure=build
