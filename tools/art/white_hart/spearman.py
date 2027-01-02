"""North Star spearman on the Guard A00 track."""
from math import sin, cos, tau
import numpy as np
import base_guard as rig
from base_guard import Mesh, body, unit, lerp

allow_margin = True
rig.PLUMP = .09
rig.HEM = .51
rig.TILT = .12


def joints(z,job):
    pose = rig.joints(z,job)
    if job == '36_1':
        # Keep the trailing boot flexed while it clears the ledge.
        foot = pose['toR']-pose['anR']
        foot_dir = unit(np.array([foot[0],foot[1],.5]))
        pose['toR'] = pose['anR']+foot_dir*np.linalg.norm(foot)
    return pose


class Watch(Mesh):
    def loft(self,mat,rings,sides=20,**kw):
        if mat == 'stud' or (mat == 'plate' and sides == 16 and len(rings)==7):
            return
        if mat == 'skirt' and len(rings)==10:
            kw['paint'] = lambda i,a: 'trim' if i==9 else 'skirt'
            rings = [(p,x*(1+.18*(i/9)**2),y) for i,(p,x,y) in enumerate(rings)]
            p,x,y = rings[-1]
            rings = rings+[(p+unit(p-rings[-2][0])*.68,x*1.02,y*1.02)]
        if mat == 'greave':
            kw['paint'] = lambda i,a: 'boot' if i>5 else 'trim' if i == 5 else 'greave'
        if mat == 'hood' and len(rings)==21:
            # Short gorget with a flared rim and overlapping steel bands.
            rings = [(p,x*.79,y*.97) for p,x,y in rings]
            mat = 'plate'
            kw['paint'] = lambda i,a: 'trim' if i in (0,12,17) else 'plate'
        if mat == 'arm':
            super().loft('plate',[(p,x*1.02,y*1.02) for p,x,y in rings],36)
            for i in (1,3,5):
                p,x,y = rings[i]
                d = unit(rings[i+1][0]-p)
                super().loft('plate',[(p+d*h,x*w,y*w) for h,w in
                             [(-1.76,.92),(-.66,1.09),(.29,1.14),(.48,1.14)]],
                             48,paint=lambda j,a:'trim' if j==2 else 'plate')
            return
        if mat == 'hood' and len(rings)==5:
            rings = [(p,x*.93,y*.86) for p,x,y in rings]
        if mat == 'helm':
            p,x,y = rings[0]
            z = unit(np.cross(x,y))
            super().loft('helm',[(p+z*h,x*w,y*w) for h,w in
                         [(-.82,1.48),(-.55,1.48),(.42,1.1),(.65,1.07)]],
                         64,paint=lambda j,a:'trim' if j==0 else 'helm')
            self.oval('brass',p+1.17*y+z*.12,(unit(x),unit(y),z),(.46,.24,.44),10,4)
        super().loft(mat,rings,sides*2,**kw)

    def polearm(self,a,b,w,v):
        axis = unit(b-a)
        socket = b-12*axis
        self.tube('staff',[a,socket],.61,12,up=w)
        for p in (a,socket-1.8*axis):
            self.tube('brass',[p,p+axis*.82],.76,12,up=w)
        # A diamond section gives the blade two distinct planes on each side.
        super().loft('point',[(socket+axis*h,w*r,v*d) for h,r,d in
                     [(-1.2,.73,.73),(2,.69,.57),(3.8,1.68,.54),
                      (5.2,1.48,.48),(10,.56,.22),(12,.04,.04)]],4)
        self.tube('trim',[socket+axis*.4,socket+axis*.88],.82,10,up=w)


def build(J,mesh_type=Watch):
    J = J.copy()
    sh = (J['shR']+J['shL'])/2
    hip = (J['hiR']+J['hiL'])/2
    z = unit(sh-hip)
    y = unit(np.cross(z,J['shR']-J['shL']))
    x = np.cross(y,z)
    # Move the complete head frame so the animated gaze is preserved.
    offset = (sh+z*6.35+y*1.17-J['head'])*np.clip((z[2]-.36)/.35,0,1)
    for key in ('head','hdf','hdu'):
        J[key] = J[key]+offset
    upright = np.clip((z[2]-.36)/.4,0,1)
    forward = unit(J['hdf']-J['head'])
    gaze = unit(.38*forward+.62*y+.12*z)
    J['hdf'] = J['head']+10*unit(lerp(forward,gaze,upright))
    J['hdu'] = J['head']+10*unit(lerp(unit(J['hdu']-J['head']),z,upright*.92))
    m = body(J,mesh_type)
    m.line = .12
    c,r,f,u = m.head_frame
    for sign in (-1,1):
        m.tube('hair',[c+r*sign*a+f*b+u*h for a,b,h in
                       [(.2,3.22,.64),(.81,3.13,.84),(1.52,2.65,.76)]],
               [.11,.19,.08],8,up=f)
    m.oval('lip',c+f*3.04-u*1.67,(r,f,u),(.62,.12,.1),8,4)
    for s in 'LR':
        k = J['kn'+s]
        shin = unit(k-J['an'+s])
        front = unit(y-shin*y.dot(shin))
        side = np.cross(front,shin)
        m.oval('plate',k+front*2.32,(side,front,shin),(1.81,.85,1.93),18,8)
    center = sh+y*4.47-z*6.28
    for a,b,h in ((x,z,1.87),(z,x,2.52)):
        m.loft('star',[(center+a*t*h,b*w,y*.23) for t,w in
                       [(-1,.025),(0,.54),(1,.025)]],6)
    belt = lerp(hip,sh,.28)
    buckle = belt+y*4.28
    m.tube('brass',[buckle+x*a+z*h for a,h in
                    [(-1,-.71),(1,-.71),(1,.71),(-1,.71),(-1,-.71)]],.18,8,up=y)
    pouch = belt-x*4.55+y*2.37-z*1.8
    m.oval('case',pouch,(x,y,z),(1.78,1.44,2.18),14,7)
    m.oval('belt',pouch+z*.77+y*.48,(x,y,z),(1.82,1.25,1.13),12,5)
    m.oval('brass',pouch+y*1.75+z*.51,(x,y,z),(.31,.21,.33),8,4)
    return m


figure = build
