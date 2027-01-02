"""Soldier B00, the North Star greatsword guard."""
from math import sin, cos, tau
import numpy as np
from base_knight import Mesh, build as fitted, joints as rig_pose, unit

allow_margin = True


def frame_drop(action):
    # Match the raised anchors of the one-legged sequences for the full cycle.
    return {'158': -2, '268': -4, '270': -4}.get(action, 0)


def joints(z,job):
    pose = rig_pose(z,job)
    if job == '36_1':
        # Flex the dangling boot and bend the knee back to clear the ledge.
        foot = pose['toR']-pose['anR']
        shin = pose['anR']-pose['knR']
        pose['anR'] = pose['knR']+unit(np.array([shin[0],-12.,-7.]))*np.linalg.norm(shin)
        pose['toR'] = pose['anR']+unit(np.array([foot[0],foot[1],1.]))*np.linalg.norm(foot)
    return pose


class Knight(Mesh):
    def loft(self,mat,rings,sides=20,**kw):
        if mat == 'paul':
            edges = (5,) if len(rings)==8 else (1,4)
            mat = lambda i,a: 'brass' if i in edges else 'paul'
        if mat == 'vamb' and len(rings)==4:
            mat = lambda i,a: 'brass' if i==0 else 'vamb'
        if mat == 'leg' and len(rings)==6:
            mat = lambda i,a: 'brass' if i==0 else 'leg'
        if mat == 'scab':
            mat = lambda i,a: 'brass' if i in (2,5) else 'scab'
        super().loft(mat,rings,4 if mat=='blade' else max(24,sides*4),**kw)

    def helmet(self):
        c,x,y,z = self.head_frame
        self.line = .24
        # A tapered steel shell with a continuous sight slit under a brass brow.
        rows = [(-4.32,3.08,3.4),(-4.06,3.08,3.4),(-.05,2.87,3.34),
                (.14,2.91,3.39),(.89,2.87,3.34),(1.13,2.86,3.33),
                (4.09,2.55,2.93),(4.32,2.54,2.94),(4.52,2.34,2.7),(4.6,.08,.09)]
        def surface(i,a):
            if i in (0,6) or (i in (2,4) and sin(a)>.38):
                return 'brass'
            return 'visor' if i==3 and sin(a)>.43 else 'helm'
        super().loft(surface,[(c+z*h,x*w,y*d) for h,w,d in rows],64)
        self.tube('brass',[c+y*d+z*h for h,d in [(-4.26,3.41),(.4,3.41),(4.4,2.96)]],
                  [.22,.21,.16],8,up=x)
        for q in (-1,1):
            for a in (.29,.63):
                for h in (-.69,-1.75,-2.81):
                    p = c+q*x*(2.97*sin(a))+y*(3.42*cos(a))+z*h
                    self.oval('visor',p,(x,y,z),(.2,.19,.22),8,4)
            for h,w,d in [(-3.81,3.12,3.47),(1.28,2.92,3.35),(3.88,2.64,3.05)]:
                for a in (.17,1.13,1.92,2.69):
                    p = c+x*q*w*sin(a)+y*d*cos(a)+z*h
                    self.oval('brass',p,(x,y,z),(.13,.13,.14),8,3)


def build(J,mesh_type=Knight):
    J = J.copy()
    sh = J['chest']
    z = unit(sh-J['pelvis'])
    y = unit(np.cross(z,J['shR']-J['shL']))
    upright = np.clip((z[2]-.38)/.4,0,1)
    offset = (sh+z*7.45+y*.67-J['head'])*upright
    J['head'] = J['head']+offset
    J['hdu'] = J.get('hdu',J['head']-offset+z*10)+offset
    m = fitted(J,mesh_type)
    m.helmet()
    # Four rays of the embroidered star meet on the breast.
    m.line=.06
    for vertical in (True,False):
        rings=[]
        for t in np.linspace(-1,1,13):
            h,a = (.795+.163*t,tau/4) if vertical else (.795,tau/4-.37*t)
            across = (m.breast(h,a-.08) if vertical else m.breast(h+.04,a))-m.breast(h,a)
            rings.append((m.breast(h,a),across*(.05+1.2*(1-abs(t))**1.6),y*.13))
        m.loft('star',rings,6)
    return m


figure = build
