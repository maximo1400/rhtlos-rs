"""North Star crossbow guard. Preserve the fitted stock and bolt tracks."""
from math import sin, cos, tau
import numpy as np
from placement import dy as frame_drop
from base_crossbowman import Mesh, build as fitted, joints, unit, lerp


allow_margin = True

class Heavy(Mesh):
    def loft(self, mat, rings, sides=20, **kw):
        if mat == 'mantle':
            # The fitted cape deforms its first seven rows by vertex index.
            z = unit(rings[-1][0]-rings[0][0])
            rings = [(p-z*(.48+.09*i),x*1.09,y*1.1) for i,(p,x,y) in enumerate(rings)]
            return super().loft(mat,rings,sides,**kw)
        if mat == 'plate' and len(rings)>2:
            return  # Hose at the knees. Keep the steel bow socket.
        if mat == 'helm':
            z = unit(rings[-1][0]-rings[0][0])
            rings = [(p+z*.105*i,x,y) for i,(p,x,y) in enumerate(rings)]
        if mat == 'mail':
            # Taper under the cape to avoid mail poking through the wool.
            widths = (.56,.88,1.) if len(rings)==3 else (.94,)*len(rings)
            rings = [(p,x*w,y*w) for (p,x,y),w in zip(rings,widths)]
        if mat == 'hauberk':
            rings = [(p,x*1.12,y*1.07) for p,x,y in rings]
        if mat == 'chain':
            kw['shape'] = lambda i,a: 1-.04*cos(6*a+.12*i)**4
            mat = lambda i,a: 'tab' if i==0 else 'chain'
        if mat == 'shoe' and len(rings)==5:
            p,x,y = rings[-1]
            rings[-1] = p,x*4,y*2
        if mat == 'limb':
            rings = [(p,x*.8,y*1.38) for p,x,y in rings]
        if mat == 'brim':
            p,x,y = rings[0]
            rings = [(p,x*1.025,y*1.025),rings[1],(rings[1][0]+unit(rings[1][0]-p)*.24,x,y)]
        super().loft(mat,rings,max(32,sides*5),**kw)


def build(J,mesh_type=Heavy,portrait=None):
    J = J.copy()
    sh = (J['shL']+J['shR'])/2
    z = unit(sh-(J['hiL']+J['hiR'])/2)
    y = unit(np.cross(z,J['shR']-J['shL']))
    x = np.cross(y,z)
    # A constant collar-to-skull offset for upright and kneeling poses.
    # Low, prone poses retain their original contact with the ground.
    upright = np.clip((z[2]-.36)/.35,0.,1.)
    # The fitted portrait projects farther out of the coif than the old face.
    head = sh+z*7.64+y*(1.1 if portrait is not None else 2.18)
    J['head'] = lerp(J['head'],head,upright)
    for s in 'LR':
        J['sh'+s] = lerp(sh,J['sh'+s],.93)-z*.48
    m = fitted(J,mesh_type)
    # Tighten the scale of the wrapped mail links on the skirt and chest.
    for i in m.uv:
        a,b,h = m.t[i]
        m.t[i] = (a*1.62,b,h*1.5)
    m.line = .15
    c,r,f,u = m.head_frame
    def at(a,b,h):
        return c+r*a+f*b+u*h
    for i in range(14):
        a = tau*i/14
        m.oval('brass',at(3.25*cos(a),3.58*sin(a)-.1,.12),(r,f,u),(.16,.16,.16),8,4)
    if portrait is not None:
        portrait(m,c,r,f,u)
    else:
        m.loft('beard',[(at(0,b,h),r*w,f*d) for h,b,w,d in
                        [(-4.32,1.43,.85,.93),(-3.7,1.4,1.85,1.88),
                         (-2.7,1.18,2.15,2.14),(-1.78,.84,2.29,2.12)]],24)
        for sign in (-1,1):
            m.tube('beard',[at(sign*a,b,h) for a,b,h in
                             [(0,3.27,-1.46),(.77,3.3,-1.67),(1.62,2.66,-2.28)]],
                   [.16,.37,.27],10,up=f)
            m.tube('beard',[at(sign*a,b,h) for a,b,h in
                             [(.24,3.31,-.22),(1,3.16,-.02),(1.7,2.6,-.04)]],
                   [.11,.2,.09],8,up=f)
    # Follow the deformed edge so the piping stays on the shoulder folds.
    edge = next(face[0] for face,mat in zip(m.f,m.m) if mat=='mantle')
    m.tube('trim',m.v[edge:edge+32]+[m.v[edge]],.22,8,up=z)
    brooch = sh+y*6.13-z*2.37
    for a,b in ((x,z),(z,x)):
        m.loft('star',[(brooch+a*h,b*w,y*.28) for h,w in
                       [(-1.52,.04),(0,.46),(1.52,.04)]],8)
    # Square brass frame around the leather waist belt.
    buckle = sh+y*4.85-z*11
    m.tube('brass',[buckle+x*a+z*b for a,b in
                    [(-1.34,-.89),(1.34,-.89),(1.34,.89),(-1.34,.89),(-1.34,-.89)]],.22,8,up=y)
    for s in 'LR':
        k,b,e,w,h = [J[j+s] for j in ('kn','an','el','wr','ha')]
        m.tube('shoe',[lerp(k,b,t) for t in (.37,.4,.55,.58,.61,.77,.88,1)],
               [2.48,2.65,2.52,2.1,2.21,1.88,2.04,1.77],16)
        m.tube('belt',[lerp(e,w,t) for t in (.22,.25,.39,.78,.94,.97)],
               [2.1,2.32,2.22,1.9,1.86,1.64],16)
        for t,v in ((.29,2.33),(.88,1.92)):
            m.tube('case',[lerp(e,w,t),lerp(e,w,t+.045)],v,12)
        # Close the fingers around the stock in its own moving frame.
        if J['state'][2]:
            axis,side = J['axis'],J['cross']
            top = unit(np.cross(side,axis))
            sign = 1 if s=='R' else -1
            p = J['origin']+axis*axis.dot(h-J['origin'])
            for i in range(4):
                q = p+axis*(i-1.5)*.57
                m.tube('hand',[q+side*sign*1.04,q-top*1.05+side*sign*.78,
                               q-top*1.14-side*sign*.62,q-side*sign*1.07],
                       [.37,.39,.36,.3],8,up=axis)
            m.oval('hand',p+top*.8+side*sign*.68,(axis,side,top),(.98,.59,.51),8,4)
    # Open bolt case at the right hip.
    a = sh+x*6.3+y*.42-z*18.9
    d = unit(z+x*.21)
    side = np.cross(y,d)
    m.tube('case',[a,a+d*6.4],[1.56,1.85],16,up=y)
    for t in (.35,5.88):
        m.tube('brass',[a+d*t,a+d*(t+.4)],1.66+.05*t,10,up=y)
    for i in range(5):
        v = a+side*cos(i*tau/5)+y*sin(i*tau/5)
        end = v+d*(9.5+.34*(i%3))
        m.tube('wood',[v+d*6,end],.19,6,up=y)
        m.tube('star',[end-d*1.65,end-d*.28,end],[.19,.44,.25],6,up=y)
    return m


figure = build
