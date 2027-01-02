"""North Star lancer, Guard B00."""
import numpy as np
import base_lancer as rig
from base_lancer import unit

allow_margin = True
rig.PLUMP = .105
rig.HEM = .62
rig.MW = 7.7
rig.BR = 5.55
rig.TILT = .26


def joints(z,job):
    pose = rig.joints(z,job)
    if job == '36_1':
        foot = pose['toR']-pose['anR']
        pose['toR'] = pose['anR']+unit(np.array([foot[0],foot[1],1.]))*np.linalg.norm(foot)
    pose['behind'] = job in ('158_1','158_2','158_3','158_4')
    if pose['behind']:
        # Only the upper shaft is visible over the parapet.
        pose['bow0']=rig.lerp(pose['bow0'],pose['bow2'],.30)
    return pose


class Lancer(rig.Mesh):
    def loft(self,mat,rings,sides=20,**kw):
        if mat == 'cape':
            kw['paint'] = lambda i,a: 'trim' if i==1 or (i<14 and abs(a-np.pi/2)<.08*(1-i/15)) else 'cape'
        if mat=='skirt' and len(rings)==10:
            kw['paint'] = lambda i,a: 'trim' if i==9 else 'skirt'
            rings=[(p,x*(1+.2*(i/9)**2),y) for i,(p,x,y) in enumerate(rings)]
        if mat=='brim':
            kw['paint'] = lambda i,a: 'brass' if i<=2 else 'brim'
        if mat=='cuff':
            kw['paint'] = lambda i,a: 'brass' if i==1 else 'cuff'
        super().loft(mat,rings,sides*(3 if mat in ("helm","hood","skin","hand") else 2),**kw)


def build(J,mesh_type=Lancer):
    j=J.copy()
    center=(j['shR']+j['shL'])/2
    z=unit(center-(j['hiL']+j['hiR'])/2)
    offset=z*(7.02-(j['head']-center).dot(z))*np.clip((z[2]-.4)/.45,0,1)
    for k in ('head','hdu','hdf'):
        j[k]=j[k]+offset
    m=rig.body(j,mesh_type)
    if J.get('behind'):
        m.f=m.f[m.legs:]
        m.m=m.m[m.legs:]
    c,x,y,z=m.mantle
    m.line=.11
    p=c+y*4.22+z*1.44
    for axis,side in [(x,z),(z,x)]:
        m.loft('star',[(p+axis*t*1.78-y*t*.41*(axis is z),side*r,y*.28)
                       for t,r in [(-1,.04),(0,.48),(1,.04)]],8)
    at,axes=m.face
    for q in (-1,1):
        m.oval('brow',at(.89*q,2.92,.53),axes,(.64,.25,.15),10,4)
    m.oval('lip',at(0,2.72,-1.71),axes,(.74,.24,.13),12,4)
    return m


figure=build
