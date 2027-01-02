"""A fitted HM08 face beneath the Guard A and Guard B mail coifs."""
from pathlib import Path
import numpy as np

with np.load(Path(__file__).with_name('robin_head.npz')) as data:
    points,faces=data['points'],data['faces']
x,y,z=points.T.copy()
# Keep the ears and cranium inside the mail, the jaw inside its lower rim.
points[:,0]*=1-.31*np.clip((abs(x)-2.25)/.93,0,1)
points[:,1]-=.83*np.clip(z/1.65,0,1)
points[:,2]-=(.33+.12*np.sign(x))*np.exp(-((z+2.42)/.59)**2-((abs(x)-1.16)/.78)**2)*np.clip(y-1.5,0,1)
points[:,2]+=.38*np.clip((-z-2)/2,0,1)
x,y,z=points[faces].mean(1).T
lip=(abs(x)<1.12)&(y>3.0)&(abs(z+2.55-.05*x*x)<.145*(1-(x/1.17)**2))
materials=np.where(lip,'mouth','portrait').tolist()


class OpenCoif:
    def loft(self,mat,rings,sides=20,**kw):
        if mat in ('skin','eye','lip','brow','hair'):
            return
        if mat=='hood' and len(rings)==5:
            rings=[(p,a,b*.87) for p,a,b in rings]
        start=len(self.t)
        super().loft(mat,rings,sides,**kw)
        if mat=='hood':
            # Strip the rig's per-part texture offset for angular mail mapping.
            offset=self.k*17.3
            self.t[start:]=[(x-offset,y,z) for x,y,z in self.t[start:]]

    def portrait(self,c,x,f,z,scale):
        sx,sy,sz=scale
        def at(a,b,h):
            return c+a*x*sx+b*f*sy+h*z*sz
        start=len(self.v)
        self.v.extend(c+points@(sx*x,sy*f,sz*z))
        self.t.extend(points)
        self.f.extend(map(tuple,start+faces))
        self.m.extend(materials)
        self.d.extend([0.]*len(points))
        self.w.extend([.035]*len(points))
        self.line=.025
        ax=x,f,z
        self.oval('mouth',at(0,3.15,-2.55),ax,(.74,.23,.13),12,8)
        for q in (-1,1):
            for mat,a,b,h,r in [
                ('sclera',1.146,2.475,-.079,(.585,.556,.549)),
                ('iris',1.119,3.018,-.083,(.288,.054,.286)),
                ('pupil',1.119,3.061,-.083,(.17,.032,.17)),
                ('white',1.12+q*.08,3.09,-.012,(.047,.025,.05))]:
                self.oval(mat,at(q*a,b,h),ax,np.multiply(r,scale),12,8)
            self.tube('arch',[at(q*a,b,h) for a,b,h in
                [(.29,3.47,.38),(.96,3.39,.5),(1.47,3.2,.67),(2.02,2.78,.48)]],
                [.04,.13,.126,.014],8,up=f)
