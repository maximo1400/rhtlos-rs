"""Closed North Star great helm. Only armour is visible on this rig."""
from math import sin, cos
import numpy as np
from knight import Knight, build as rig, joints, unit, frame_drop
from base_knight import Mesh

allow_margin=True


class GreatHelm(Knight):
    def helmet(self):
        c,x,y,z=self.head_frame
        self.line=.055
        # Rolled edges, a recessed eye slit and three hammered crown bands.
        rows=[(-4.35,3.02,3.35),(-4.24,3.13,3.45),(-4.04,3.13,3.45),
              (-3.97,3.02,3.34),(-.29,2.89,3.35),(-.18,2.98,3.42),
              (.05,2.98,3.42),(.12,2.76,3.12),(.81,2.76,3.12),
              (.88,2.95,3.42),(1.11,2.95,3.42),(1.2,2.84,3.3),
              (3.95,2.57,2.96),(4.04,2.66,3.04),(4.26,2.66,3.04),
              (4.39,2.54,2.92),(4.56,2.31,2.65),(4.64,.04,.05)]
        def surface(i,a):
            if i in (0,1,13,14) or (i in (5,9) and sin(a)>.22):
                return 'brass'
            return 'visor' if i==7 and sin(a)>.38 else 'helm'
        Mesh.loft(self,surface,[(c+z*h,x*w,y*d) for h,w,d in rows],112)
        self.tube('brass',[c+y*d+z*h for h,d in [(-4.32,3.4),(-.2,3.41),
                  (1.14,3.43),(4.19,3.04),(4.42,2.89)]],[.2,.25,.28,.19,.12],8,up=x)
        for q in (-1,1):
            # Brass hinges at the temples and sunken vents on both cheeks.
            for h in (-1.85,.35,2.28):
                w=np.interp(h,[-4,0,1.2,4],[3.04,2.9,2.84,2.57])
                p=c+q*x*w+z*h
                self.oval('brass',p,(x,y,z),(.18,.4,.42),8,7)
                self.oval('helm',p+q*x*.16,(x,y,z),(.09,.2,.2),8,6)
            for h,w,d in [(-3.68,3.04,3.37),(1.41,2.86,3.33),(3.71,2.64,3.04)]:
                for a in (.19,.89,1.32,1.92,2.69):
                    p=c+x*q*w*sin(a)+y*d*cos(a)+z*h
                    self.oval('brass',p,(x,y,z),(.115,.12,.115),7,5)
            for row in range(3):
                h=-.84-.99*row
                w,d=2.91-.03*h,3.4
                for a in (.25,.497,.744):
                    n=unit(q*x*sin(a)+y*cos(a))
                    across=np.cross(n,z)
                    p=c+q*x*w*sin(a)+y*d*cos(a)+z*h
                    Mesh.loft(self,lambda i,a:'visor' if i>=2 else 'helm',
                              [(p+n*b,across*r,-z*r) for b,r in
                               [(-.15,.34),(.04,.32),(.125,.265),(.11,.206),(.025,.19),(.018,.01)]],20)


def build(j):
    return rig(j,GreatHelm)


figure=build
