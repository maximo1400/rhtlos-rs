"""Merry Men bowman with a fitted HM08 face under the forester's hood."""
from pathlib import Path
import numpy as np
from forester import Bowman, fitted, joints as fitted_joints, unit

allow_margin=True
with np.load(Path(__file__).with_name('robin_head.npz')) as data:
    points,faces=data['points'],data['faces']
x,y,z=points.T.copy()
front=np.clip(y-1,0,1)
# Ease the inherited smile, retain the chin and tuck the ears inside the hood.
points[:,2]-=(.225+.095*np.sign(x))*np.exp(-((z+2.43)/.62)**2-((abs(x)-1.2)/.68)**2)*front
points[:,2]+=.10*np.clip((-z-1.6)/2.52,0,1)
points[:,0]*=1-.12*np.clip((abs(x)-2.4)/.87,0,1)
points[:,1]+=.09*np.exp(-((z+1.04)/.73)**2-((abs(x)-1.62)/.8)**2)*front
points[:,0]*=1-.075*np.clip((-z-1.5)/2.5,0,1)
# The crown is enclosed by the hood. Keep the scalp below the folded rim.
points[:,2]-=.56*np.maximum(z-1.42,0)
points[:,1]-=.91*np.maximum(z-1.42,0)
x,y,z=points[faces].mean(1).T
lips=(abs(x)<1.09)&(y>3.02)&(abs(z+2.58-.09*x*x)<.205*(1-(x/1.13)**2))
materials=np.where(lips,'mouth','portrait').tolist()


def joints(z,key):
    j=fitted_joints(z,key)
    # Rest frames also occur at the ends of other actions. Match their
    # pose data so the head stays aligned across shared sprite frames.
    if key.startswith(('0_','3_')) or np.array_equal(z[key],z['3_0'],equal_nan=True):
        shoulders=(j['shL']+j['shR'])*.5
        up=unit(shoulders-(j['hiL']+j['hiR'])*.5)
        forward=unit(np.cross(up,j['shR']-j['shL']))
        offset=j['head']-shoulders
        j['head']=j['head']-forward*(offset@forward-.68)*.94-up*(1.36+.75*(offset@up-8))
        gaze=unit(j['face'])
        j['face']=unit(gaze-up*(gaze@up-.065)*.91)
    # Keep the arrow tip inside the sprite during the upward nocking pose.
    # Pivot the bow, shaft and gripping hand together about the nock.
    if key=='87_4':
        pivot=j['bowK']
        up=np.array([0.,0.,1.])
        forward=unit((j['arrT']-pivot)*[1,1,0])
        c,s=np.cos(.62),np.sin(.62)
        for part in ('bowU','bowD','bowG','arrT','haL','wrL'):
            v=j[part]-pivot
            j[part]=j[part]+forward*((c-1)*(v@forward)+s*v[2])+up*((c-1)*v[2]-s*(v@forward))
    if 87 <= int(key.split('_')[0]) <= 94:
        # Track the target during the reach, then sight along the arrow.
        j['face']=unit(j['arrT']-j['bowK']) if j['bowF'][1] else unit(np.array([-.14,1.,.07]))
        shoulders=(j['shL']+j['shR'])*.5
        up=unit(shoulders-(j['hiL']+j['hiR'])*.5)
        j['head']-=up*.8*((j['head']-shoulders)@up-6.8)
    return j


class Archer(Bowman):
    def draw_face(self,p,ax):
        # Keep the eyes, brow and hair in the same local frame as the skull.
        center=p(0,-.14,.0)
        ax=np.array(ax)*np.array([.916,.96,1.02])[:,None]
        def p(a,b,h):
            return center+np.array([a,b,h])@ax
        start=len(self.v)
        self.v.extend(p(0,.56,.17)+points@ax)
        self.t.extend(points)
        self.f.extend(map(tuple,start+faces))
        self.m.extend(materials)
        self.w.extend([.04]*len(points))
        self.d.extend([0.]*len(points))
        self.line=.024
        self.oval('mouth',p(0,3.45,-2.32),ax,(1.02,.33,.2),20,10)
        for q in (-1,1):
            for mat,a,b,h,r in [
                ('sclera',1.146,3.035,.091,(.585,.556,.549)),
                ('iris',1.119,3.578,.087,(.295,.054,.276)),
                ('eye',1.119,3.621,.087,(.185,.032,.186)),
                ('white',1.12+q*.08,3.65,.158,(.047,.025,.05))]:
                self.oval(mat,p(q*a,b,h),ax,r,20,12)
            self.tube('brow',[p(q*a,b,h) for a,b,h in
                       [(.45,3.94,.66),(.89,3.91,.72),(1.46,3.75,.75+.04*q),
                        (1.77,3.56,.85),(2.16,3.23,.66)]],[.028,.116,.137,.09,.016],10)
        # Unequal locks follow the diagonal fold of the wool.
        for a,end in [(-1.64,.11),(-1.25,.54),(-.84,.86),(-.33,1.16),(.16,1.41),(.72,1.48),(1.28,1.11)]:
            b=3.84-.16*a*a
            self.tube('hair',[p(a+.64,b-.97,2.12),p(a+.54,b-.35,1.92),
                       p(a,b+.09,1.49+.21*a),p(a-.45,b-.14,end)],
                      [.17,.42,.36,.018],14)
        self.line=.08

    def draw_fringe(self,p):
        # The fitted fringe is part of draw_face.
        pass

    def draw_hood(self,p,ax):
        # Slant the leading edge over the temples and leave the jaw clear.
        def fold(a,b,h):
            edge=np.clip((b-1.)/1.6,0,1)*np.clip((h+.6)/2,0,1)
            return p(.96*a,b+1.13*edge,h+edge*(.17*a-.59))
        super().draw_hood(fold,ax)
        for side in (-1,1):
            for i in range(3):
                a=side*(2.07+.21*i)
                self.tube('hair',[p(a,2.16,1.49),p(a,2.61,.27),
                          p(a+.21*side,2.28,-1.58),p(a+.52*side,1.43,-2.78-.31*i),
                          p(a+.82*side,1.61,-2.91-.29*i)],
                          [.31,.44,.41,.29,.018],14)


def build(j):
    return fitted(j,Archer)


figure=build
