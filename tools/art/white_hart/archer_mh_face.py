"""HM08 head shared by the two North Star ranged guards."""
from pathlib import Path
import numpy as np

with np.load(Path(__file__).with_name('robin_head.npz')) as data:
    points,faces=data['points'],data['faces']
x,y,z=points.T.copy()
# Trim the crown inside the helmet and move the ears inside the coif.
points[:,0]*=1-.31*np.clip((abs(x)-2.21)/.94,0,1)
points[:,0]*=1-.25*np.clip(z/1.83,0,1)
points[:,1]-=1.08*np.clip(z/1.66,0,1)*np.clip(y/1.6,0,1)
points[:,1]+=1.34*np.clip((-y-1.73)/1.56,0,1)
points[:,2]+=.42*np.clip((-z-3.23)/1.19,0,1)*np.clip((1.8-y)/1.6,0,1)
points[:,2]-=(.37+.12*np.sign(x))*np.exp(-((z+2.42)/.61)**2-((abs(x)-1.16)/.78)**2)*np.clip(y-1.5,0,1)
x,y,z=points[faces].mean(1).T
lip=(abs(x)<1.15)&(y>3.02)&(abs(z+2.68)<.14*(1-(x/1.18)**2))
materials=np.where(lip,'mouth','portrait').tolist()
beard=(z<(-3.03+.39*abs(x)))&(y>.67)
bearded=np.where(beard,'beard',materials).tolist()


class FittedFace:
    def loft(self,mat,rings,sides=20,**kw):
        if mat not in ('skin','eye'):
            super().loft(mat,rings,sides,**kw)


def face(m,c,x,f,u,heavy=False):
    size=np.array([.94,.93,.8] if heavy else [.72,.79,.74])
    origin=c+(.48 if heavy else .37)*f-(.79 if heavy else .26)*u
    axes=x,f,u
    basis=size[:,None]*np.array(axes)
    def at(a,b,h):
        return origin+np.array([a,b,h])@basis
    # The top of the heavy coif sits beneath the metal band.
    if heavy:
        for i in {i for indices,mat in zip(m.f,m.m) if mat=='hood' for i in indices}:
            v=m.v[i]-c
            height=v@u
            if height>-.14:
                m.v[i]-=u*(height+.14)+.09*(v-u*height)
    start=len(m.v)
    m.v.extend(origin+points@basis)
    m.t.extend(points)
    m.f.extend(map(tuple,start+faces))
    m.m.extend(bearded if heavy else materials)
    m.w.extend([.035]*len(points))
    m.d.extend([0.]*len(points))
    m.line=.025
    m.oval('mouth',at(0,3.17,-2.66),axes,size*[1.07,.28,.16],16,8)
    for q in (-1,1):
        for mat,a,b,h,r in [
            ('sclera',1.146,2.475,-.079,(.585,.556,.549)),
            ('iris',1.119,3.018,-.083,(.269,.054,.267)),
            ('pupil',1.119,3.061,-.083,(.16,.032,.165)),
            ('white',1.12+q*.08,3.09,-.012,(.051,.026,.054))]:
            m.oval(mat,at(q*a,b,h),axes,size*r,10,6)
        m.tube('brow',[at(q*a,b,h) for a,b,h in
               [(.28,3.48,.28),(.91,3.39,.44),(1.44,3.21,.61),(2.07,2.76,.45)]],
               [.04,.155,.14,.02],8,up=f)
        if heavy:
            m.tube('beard',[at(q*a,b,h) for a,b,h in
                   [(-.07,3.62,-2.1),(.69,3.57,-2.23),(1.19,3.31,-2.5),
                    (1.65,2.87,-2.99)]],[.11,.26,.22,.06],8,up=f)
    m.line=.15
