"""Little John, White Hart costume on the fitted staff rig."""
from math import sin, cos
import numpy as np
from base_john import Mesh, body, joints, cloak, falling, unit, lerp, curve


class Woodsman(Mesh):
    def loft(self, mat, rings, sides=20, **kw):
        if mat in ('cape', 'tunic', 'skirt', 'boot', 'hose', 'staff', 'hand'):
            sides *= 2
        if mat == 'cape' and len(rings) == 17:
            kw['paint'] = lambda i, a: 'trim' if i == 16 else 'cape'
        if mat == 'trim':
            kw['paint'] = lambda i, a: 'gold' if i == 1 else 'trim'
        super().loft(mat, rings, sides, **kw)


def rolled_sleeve(m, sh, el, wr):
    # Keep the rolled edge on the upper arm even at full elbow flexion.
    pts = curve([lerp(sh, el, .42), lerp(sh, el, .64), lerp(sh, el, .89), el], 4)
    m.tube('sleeve', pts, curve([1.23,2.06,2.1,1.88],4), 36,
           shape=lambda i,a: 1+.052*sin(4*a+i*.43))
    m.tube('sleeve', [lerp(sh,el,t) for t in (.66,.71,.77,.79,.86,.92,.96)],
           [2.22,2.65,2.54,2.37,2.68,2.57,2.06], 36,
           shape=lambda i,a: 1+.043*sin(3*a+i*.6))
    m.line = .26
    m.tube('hand', [lerp(el,wr,t) for t in (-.09,.04,.21,.34,.56,.81,1.08)],
           [1.35,1.55,1.76,1.68,1.42,1.13,1.08], 28)
    m.tube('strap', [lerp(el,wr,t) for t in (.74,.77,.9,.93)],
           [1.29,1.46,1.39,1.18], 24)
    m.line = .55


def portrait(m, J, sc, bz, H, nk, cx, cy, draw_head=None):
    h = J['head']
    f, z = unit(J['hdf']-h), unit(J['hdu']-h)
    x = unit(np.cross(f, z))
    z = np.cross(x, f)
    f, z = f*cos(.23)+z*sin(.23), z*cos(.23)-f*sin(.23)
    axes = x, f, z
    def at(a, b, c):
        return h+x*a+f*(b+.7)+z*(c+1.85)

    # Set the hood down on the shoulder blades. Cut the front of the
    # mantle lower between the shoulders to open the throat.
    cloth = {i for face, mat in zip(m.f, m.m) if mat in ('cape','lining')
             for i in face}
    ids = sorted(cloth)
    v = np.array(m.v)[ids]
    local = v-sc
    fall = np.clip((local@bz+7)/9,0,1)*np.clip((9-abs(local@cx))/5,0,1)
    fall *= 1.6+3.55*np.clip((local@cy+1)/6,0,1)
    # Slope the mantle toward the upper arm and fade out before the sleeve.
    outer = np.clip((abs(local@cx)-3.1)/5.4,0,1)
    fall += 2.35*outer*np.clip((local@bz+5.4)/6,0,1)
    for i, point in zip(ids, v-fall[:,None]*bz):
        m.v[i] = point

    m.line = .14
    m.loft('complexion', [(p,cx*w,cy*d) for p,w,d in [
        (sc-bz*3.6+cy*1.2,4.4,4.4), (sc-bz*1.45+cy*.85,3.95,4.0),
        (sc+cy*.65,3.2,3.22), (sc+bz*2+cy*.35,2.35,2.4),
        (at(0,-.6,-3.3),2.09,2.25), (at(0,-.5,-1),2.13,2.25)]],32)
    if draw_head is not None:
        return draw_head(m, axes, at)
    m.oval('complexion', at(0,0,0), axes, (2.64,3.04,3.67), 32, 16)
    m.oval('hair', at(0,-1.38,.7), axes, (3.05,2.55,3.77), 32, 12)
    m.oval('beard', at(0,1.52,-3.53), axes, (3.13,2.31,2.48), 32, 12)
    m.line = .065

    def lock(mat, points, radii):
        m.tube(mat, curve([at(*p) for p in points], 3), curve(radii, 3), 10)

    for s in (-1, 1):
        m.oval('cheek', at(s*2.67,.08,-.48), axes, (.48,.7,1.02), 12, 6)
        m.oval('cheek', at(s*1.43,2.1,-.89), axes, (.98,.66,.79), 16, 8)
        m.oval('sclera', at(s*1.09,2.76,.04), axes, (.58,.18,.25), 12, 6)
        m.oval('eye', at(s*1.02,2.91,.04), axes, (.23,.14,.24), 12, 6)
        lock('brow', [(s*.26,3,.52),(s*1.21,2.83,.88),(s*2.07,2,.57)], [.16,.31,.08])
        lock('beard', [(s*2.45,1.1,.8),(s*2.56,1.3,-1.7),(s*2.9,1.55,-3.5),
                       (s*2.1,2,-5.28)], [.45,.64,.8,.09])
        lock('lock', [(s*.05,3.44,-1.45),(s*1.1,3.49,-1.59),(s*2.16,2.95,-2.1),
                      (s*2.88,2.43,-1.83)], [.32,.49,.4,.04])
        for i in range(4):
            b = 1.7-i*1.18
            w = 2.36+.43*sin(i)
            lock('hair' if i%2 else 'lock', [(s*1.36,b,3.2),(s*w,b-.47,2.12),
                 (s*(w+.32),b-1.32,.33-i*.57),(s*(w+1.16),b-1.76,.5-i*.78)],
                 [.59,.9,.61,.05])
    for i in range(-3,4):
        a = i*.79
        b = 3.43-.19*a*a
        lock('beard' if i%2 else 'lock', [(a,b,-2.91),(a*1.06,b+.14,-4.17),
             (a*1.08+.3,b-.34,-5.31+.18*a*a),(a*.93+.62,b-.51,-6.14+.26*a*a)],
             [.46,.67,.52,.05])
    m.oval('smile', at(0,3.62,-2.48), axes, (1.31,.32,.56), 16, 8)
    lock('sclera', [(-1.14,3.78,-2.23),(0,3.96,-2.39),(1.14,3.78,-2.23)], [.05,.19,.05])
    m.loft('bridge', [(at(0,b,c),x*w,f*d) for b,c,w,d in
            [(3,-1.29,.57,.55),(3.42,-.89,.81,.72),(3.26,-.42,.57,.5),(2.9,.72,.3,.27)]], 20)
    for i in range(5):
        b = 2.02-i*.87
        lock('lock' if i in (0,3) else 'hair', [(-2.88,b-.7,1.62),(-1.7,b,2.78),
             (.74,b,3.63+.31*sin(i)),(2.34,b-.19,2.94),(2.87,b-.52,2.33)],
             [.16,.76,.94,.67,.09])


def build(J, sculpt=portrait):
    if 'clk' in J:
        return cloak(J)
    m = body(J, Woodsman, sculpt, rolled_sleeve)
    if 'bow0' in J:
        m.line = .1
        for a, b in ((J['bow0'], J['bow2']), (J['bow2'], J['bow0'])):
            d = unit(b-a)
            for mat, start, end in [('brass',0,1.28), ('leather',1.28,4.4), ('brass',4.4,4.95)]:
                m.tube(mat, [a+d*start,a+d*end], 1.27, 20)
    return falling(m,J) if 'clo' in J else m


figure = build
