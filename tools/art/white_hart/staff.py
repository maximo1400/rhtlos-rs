"""MerryManStaff shares the forester's rig with MerryManBow."""
from math import sin, cos
import numpy as np
from hart_bowman import Bowman, fitted, joints, unit


class StaffFighter(Bowman):
    def loft(self,mat,rings,sides=20,**kw):
        if mat == 'staff':
            sides = 20
            rings = [(p,x*1.17,y*1.17) for p,x,y in rings]
        if mat in ('sleeve','tab'):
            rings = [(p,x*1.035,y*1.035) for p,x,y in rings]
        super().loft(mat,rings,sides,**kw)

    def costume(self,j,at,x,y,z):
        start = len(self.v)
        super().costume(j,at,x,y,z)
        # Lift the cape edge over the forward arms in the two-handed guard.
        cloth = {i for face,mat in zip(self.f,self.m) if mat in ('mantle','gold')
                 for i in face if i >= start}
        for i in cloth:
            pos = self.v[i]-at(0,0,0)
            lateral = pos@x
            s = 'R' if lateral>0 else 'L'
            arm = unit(j['el'+s]-j['sh'+s])
            lift = min(1,max(0,(lateral**2-20)/53))*min(1,max(0,(1-pos@z)/4))
            self.v[i] += lift*(z*(1.35+1.75*max(0,arm@y))+y*.68)

    def staff_grip(self,j,w,h):
        a,b = j['bowD'],j['bowU']
        d = unit(b-a)
        grip = a+d*np.dot(h-a,d)
        # The off hand comes free when he falls or reaches out.
        if np.linalg.norm(grip-h)>1.6:
            return False
        if d@(j['haR']-j['haL'])<0:
            d = -d
        across = unit(np.cross(d,w-grip))
        out = np.cross(d,across)
        self.line = .07
        self.oval('hand',grip,(across,out,d),(1.43,1.38,1.79),18,8)
        for offset in (-1.25,-.41,.43,1.27):
            self.tube('hand',[grip+d*offset+1.29*(across*cos(t)+out*sin(t))
                              for t in np.linspace(-.68,3.47,9)],.47,10)
        sign = 1 if grip@d < ((j['haL']+j['haR'])/2)@d else -1
        self.tube('hand',[grip+d*sign*1.61-across,grip+d*sign*1.55+out-across,
                          grip+d*sign*.82+out*1.58],[.61,.6,.42],12)
        self.line = .14
        return True

    def portrait(self,j,at,z):
        a,b = j['bowD'],j['bowU']
        for end,other in ((a,b),(b,a)):
            d = unit(other-end)
            self.tube('iron',[end+d*t for t in (-.12,.15,2.52,2.77)],[.89,1.07,1.05,.95],20)
            self.tube('brass',[end+d*2.59,end+d*3.04],1.09,16)
        super().portrait(j,at,z)
        self.draw_beard(j,z)

    def draw_beard(self,j,z):
        f = unit(j['face'])
        r = unit(np.cross(f,z))
        up = np.cross(r,f)
        def point(x,y,h):
            return j['head']+r*x+f*y+up*h
        self.line = .06
        self.oval('beard',point(0,1.84,-3.02),(r,f,up),(2.38,2.07,1.59),24,10)
        for s in (-1,1):
            self.tube('beard',[point(s*2.52,1.67,-.23),point(s*2.28,2.03,-1.82),
                               point(s*1.73,2.86,-3.68)],[.36,.62,.41],12)
            self.tube('beard',[point(0,3.97,-1.43),point(s*.88,3.81,-1.49),
                               point(s*1.56,3.34,-1.79),point(s*2,2.93,-2.09)],
                      [.23,.36,.29,.09],12)
        for i in range(-4,5):
            x = i*.47
            y = 3.86-.23*x*x
            self.tube('whisker' if i in (-3,-1,2) else 'beard',
                      [point(x,y,-2.54),point(x,y+.09,-3.27),
                       point(x*.91,y-.22,-3.98+.15*x*x),point(x*.74,y-.61,-4.65+.23*x*x)],
                      [.19,.33,.29,.05],10)


def build(j):
    return fitted(j,StaffFighter)


figure = build
