"""North Star spearman with a broad HM08 jaw and raised kettle brim."""
from spearman import Watch, build as rig, joints, unit
from guard_portrait import OpenCoif

allow_margin=True


class Spearman(OpenCoif,Watch):
    def loft(self,mat,rings,sides=20,**kw):
        if mat=='helm':
            z=unit(rings[-1][0]-rings[0][0])
            rings=[(p+z*.65,a,b) for p,a,b in rings]
        super().loft(mat,rings,sides,**kw)


def build(j):
    m=rig(j,Spearman)
    c,x,f,z=m.head_frame
    m.portrait(c+.78*f-.21*z,x,f,z,(.83,.82,.78))
    return m


figure=build
