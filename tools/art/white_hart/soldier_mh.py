"""North Star soldier with a fitted HM08 face inside his mail coif."""
from pathlib import Path
import numpy as np
from watch import Guard, build as rig, joints, unit

allow_margin=True
with np.load(Path(__file__).with_name('robin_head.npz')) as data:
    points,faces=data['points'],data['faces']
x,y,z=points.T.copy()
# Pull in the ears and crown beneath the iron cap and dark mail.
points[:,0]*=1-.26*np.clip((abs(x)-2.3)/.9,0,1)
points[:,1]+=.16*np.exp(-((z+1.21)/.76)**2)*np.clip(y-3.,0,1)
points[:,2]-=(.35+.12*np.sign(x))*np.exp(-((z+2.42)/.61)**2-((abs(x)-1.16)/.78)**2)*np.clip(y-1.5,0,1)
points[:,1]-=.76*np.clip(z/1.4,0,1)
points[:,0]*=1-.16*np.clip(z/2.5,0,1)
x,y,z=points[faces].mean(1).T
lips=(abs(x)<1.1)&(y>3.0)&(abs(z+2.68)<.16*(1-(x/1.2)**2))
materials=np.where(lips,'mouth','portrait').tolist()


class Watchman(Guard):
    def loft(self,mat,rings,sides=20,**kw):
        # Skip the low-poly face primitives from the shared armour rig.
        if mat not in ('skin','eye','lip'):
            super().loft(mat,rings,sides,**kw)


def portrait(m,c,x,f,z):
    ax=x,f,z
    def at(a,b,h):
        return c+.84*a*x+(.51+.9*b)*f+(.8*h-.16)*z
    # Tuck the upper coif under the helmet to keep mail out of the steel.
    hood={i for indices,mat in zip(m.f,m.m) if mat=='hood' for i in indices}
    for i in hood:
        h=(m.v[i]-c)@z
        if h>.12:
            m.v[i]=m.v[i]-z*(h-.12)*.88
    base=len(m.v)
    m.v.extend(at(0,0,0)+points@(.84*x,.9*f,.8*z))
    m.t.extend(points)
    m.f.extend(map(tuple,base+faces))
    m.m.extend(materials)
    m.w.extend([.04]*len(points))
    m.d.extend([0.]*len(points))
    m.line=.025
    m.oval('mouth',at(0,3.15,-2.68),ax,(.89,.29,.16),14,8)
    for q in (-1,1):
        for mat,a,b,h,r in [
            ('sclera',1.146,2.475,-.079,(.49,.5,.44)),
            ('iris',1.119,3.018,-.083,(.225,.044,.21)),
            ('pupil',1.119,3.061,-.083,(.131,.028,.14)),
            ('white',1.12+q*.08,3.09,-.012,(.042,.019,.04))]:
            m.oval(mat,at(q*a,b,h),ax,r,12,8)
        m.tube('brow',[at(q*a,b,h) for a,b,h in
               [(.28,3.48,.3),(.91,3.39,.47),(1.44,3.21,.64),(2.07,2.76,.45)]],
               [.046,.157,.144,.02],10,up=f)
        m.tube('whisker',[at(q*a,b,h) for a,b,h in
               [(-.05,3.61,-2.09),(.55,3.57,-2.12),(1.,3.33,-2.28),
                (1.42,3.01,-2.53),(1.66,2.83,-2.72)]],
               [.112,.233,.194,.11,.018],10,up=f)


def build(j):
    return rig(j,Watchman,portrait)


figure=build
