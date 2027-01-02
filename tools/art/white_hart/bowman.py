"""White Hart woodland archer on the MerryManBow animation tracks."""
from math import cos, sin, pi, tau
import numpy as np
from base_bowman import Mesh, figure as fitted, joints, lerp, unit


class Bowman(Mesh):
    def loft(self,mat,rings,sides=20,**kw):
        if mat in ('shoe','sleeve','belt','tab','hand','hose','case','wood','feather'):
            sides *= 4
        if mat == 'tab':
            kw['shape'] = lambda i,a: 1+(.026+.039*max(0,1-i/9))*sin(9*a+.09*i)
            kw['dark'] = lambda t,a: .26*abs(cos(5*a+t))**8
            mat = lambda i,a: 'hoodlip' if i==0 else 'tab'
        if mat == 'sleeve':
            if len(rings) == 3 and np.linalg.norm(rings[0][1]) > 1.8:
                # Taper the upper arm inside the mantle.
                rings = [(p,a*r,b*r) for (p,a,b),r in zip(rings,(.51,.72,1))]
            kw['shape'] = lambda i,a: 1+.04*cos(5*a+i)
        super().loft(mat,rings,sides,**kw)

    def costume(self,j,at,x,y,z):
        self.line = .14
        # Scalloped wool above the upper arms, with a low opening at the neck.
        rows = [(-4.5,10.56,5.7),(-4.1,10.66,5.78),(-3.66,10.56,5.74),
                (-2.4,10.25,5.68),(-1,9.5,5.46),(.25,8.74,5.13),
                (1.26,6.85,4.45),(2,4.25,3.62),(2.3,3.1,2.9)]
        self.loft(lambda i,a:'gold' if i==1 else 'mantle',
                  [(at(0,-.15,h),x*w,y*d-z*1.46) for h,w,d in rows],72,
                  base='mantle',shape=lambda i,a:1+.046*cos(7*a)*(1-i/9))
        for s in (-1,1):
            self.tube('mantle',[at(s*a,b,h) for a,b,h in
                [(0,-4,2.2),(3,-3.6,2),(4.8,-1,1.29),(4.16,2,.48),(2.4,4.4,-.93),(0,5,-1.6)]],
                [1.22,1.36,1.18,.86,.79,.5],24)
        if j['bowF'][2] >= 0:
            # The quiver strap disappears under the cape.
            self.tube('case',[at(a,b,h) for a,b,h in
                  [(3.9,3.6,-3),(2,4.65,-5.2),(-.3,4.86,-7.35),(-2.6,4.24,-10),(-4.7,3.15,-12)]],
                  [(.7,.25)]*5,16,up=y)
        self.tube('brass',[at(a,5.06,h) for a,h in
                  [(-1.26,-13),(1.26,-13),(1.26,-11),(-1.26,-11),(-1.26,-13)]],.27,12)
        self.oval('case',at(4.65,3.98,-14.5),(x,y,z),(2.01,1.42,2.48),24,12)
        self.oval('leather',at(4.65,4.36,-13.69),(x,y,z),(2.08,1.23,1.41),24,10)
        self.oval('brass',at(4.65,5.64,-14),(x,y,z),(.35,.22,.35),12,6)
        # Oak sprig pin at the gathered shoulder.
        pin = at(-1.6,5.37,-2.9)
        self.tube('gold',[pin-x*.96-z*1.02,pin+x*.94+z*1.16],.16,10)
        for i in range(3):
            o = pin+(x+z)*(.47*i-.51)
            for s in (-1,1):
                self.tube('gold',[o,o+(x-z)*s*.32+(x+z)*.19,o+(x-z)*s*.52+(x+z)*.4],
                          [.11,.26,.03],10)
        # Brass nocks.
        if j['bowF'][2] >= 0 and j['bowF'][0]:
            for tip in ('bowU','bowD'):
                end = j[tip]
                direction = unit(j['bowG']-end)
                self.tube('brass',[end,end+direction*1.22],[.47,.55],16)
        for s in 'LR':
            sh,e,w,h = (j[t+s] for t in ('sh','el','wr','ha'))
            self.tube('sleeve',[lerp(sh,e,t) for t in (.44,.55,.62,.69,.76,.85,.91,1)],
                      [1.06,1.54,2.14,2.04,2.38,2.19,2.26,1.94],14)
            self.tube('sleeve',[lerp(e,w,t) for t in (-.03,.1,.17,.25,.32)],
                      [1.87,2.12,1.95,2.16,1.79],14)
            self.tube('leather',[lerp(e,w,t) for t in (.3,.36,.43,.84,.91,.95)],
                      [1.87,2,1.95,1.63,1.72,1.54],24)
            for t in (.37,.87):
                self.tube('belt',[lerp(e,w,t),lerp(e,w,t+.06)],2.17-.48*t,12)
            arm = unit(w-e)
            across = unit(np.cross(arm,y if abs(arm@y)<.94 else z))
            outward = np.cross(across,arm)
            for t in (.49,.61,.73):
                o = lerp(e,w,t)+outward*(2.12-.57*t)
                for sign in (-1,1):
                    self.tube('lace',[o-sign*.55*across-arm*.42,o+sign*.55*across+arm*.42],.11,8)
            k,a = j['kn'+s],j['an'+s]
            self.tube('shoe',[lerp(k,a,t) for t in (.43,.47,.51,.58,.62,.67)],
                      [2.49,2.76,2.72,2.55,2.67,2.01],14,
                      shape=lambda i,a:1+.043*sin(4*a+i*.5))
            if self.staff_grip(j,w,h):
                continue
            if j['bowF'][2] >= 0 and j['bowF'][0] and np.linalg.norm(j['bowG']-h)<1.8:
                d = unit(j['bowU']-j['bowD'])
                grip = j['bowG']
                front = unit(np.cross(d,w-grip))
                side = np.cross(d,front)
                self.tube('belt',[grip-d*2.11,grip+d*2.11],.9,16)
                for offset in (-1.24,-.42,.4,1.22):
                    self.tube('hand',[grip+d*offset+1.04*(front*cos(t)+side*sin(t))
                                      for t in np.linspace(-.5,3.51,8)],.46,10)
            else:
                d = unit(h-w)
                side = unit(np.cross(d,z if abs(d@z)<.9 else y))
                for i in range(4):
                    o = h+side*(i-1.5)*.54
                    self.tube('hand',[o-d,o,o+d*.72],[.43,.44,.31],8)
        self.portrait(j,at,z)

    def staff_grip(self,j,w,h):
        return False

    def portrait(self,j,at,z):
        self.at['head'] = len(self.v)
        c,f = j['head'],unit(j['face'])
        r = unit(np.cross(f,z))
        u = np.cross(r,f)
        ax = r,f,u
        def p(a,b,h):
            return c+r*a+f*b+u*h
        self.line = .08
        self.tube('throat',[at(0,0,0),at(0,.76,2.45),p(0,.4,-2),p(0,.4,0)],
                  [2.95,2.35,1.99,2.1],28)
        self.draw_face(p,ax)
        self.draw_hood(p,ax)

    def draw_hood(self,p,ax):
        r,f,_ = ax
        # A rounded hood with an open face, cut back beneath the chin.
        shell=[]
        for i in range(25):
            a = -1.47+3*i/24
            shell.append((p(0,-.85,4.55*sin(a)),r*3.91*cos(a),f*3.68*cos(a)))
        self.loft('hood',shell,80,shape=lambda i,a:1+.035*cos(7*a+.14*i))
        self.draw_fringe(p)
        for s in (-1,1):
            self.tube('hood',[p(s*w,b,h) for w,b,h in
                [(0,2.54,3.81),(1.7,2.37,3.38),(3,1.8,2.36),(3.44,.96,.64),
                 (3.41,.57,-1.29),(3.19,.09,-2.95),(3.54,-.88,-4.31),(3.13,-1.65,-5.53)]],
                [.39,.54,.72,.82,.91,1.08,1.13,.79],22)
            self.tube('hoodlip',[p(s*w,b,h) for w,b,h in
                [(0,3.18,3.46),(1.7,3.01,3.18),(2.92,2.51,2.21),(3.39,1.8,.51),
                 (3.38,1.44,-1.38),(3.22,1.08,-2.92),(3.7,.14,-4.35)]],
                [.19,.22,.21,.26,.31,.34,.23],16)
            for i in range(4):
                self.tube('hair',[p(s*2.48,1.8,.76-i*.59),p(s*2.88,1.67,-.36-i*.59),
                          p(s*2.65,1.41,-1-i*.59),p(s*3.1,.97,-1.32-i*.59)],
                          [.36,.47,.31,.045],12)

    def draw_fringe(self,p):
        # Dark curls under the forward edge of the hood.
        for i in range(7):
            a = (i-3)*.53
            self.tube('hair',[p(a-.62,2.19,2.92),p(a,2.73,2.37),
                       p(a+.42,3.11-.13*a*a,1.99),p(a+.36,3.26-.14*a*a,1.39+.21*sin(i))],
                      [.21,.46,.36,.04],16)

    def draw_face(self,p,ax):
        r,f,_ = ax
        self.oval('complexion',p(0,.5,0),ax,(2.81,3.2,3.74),44,24)
        self.oval('stubble',p(0,1.44,-1.96),ax,(2.29,2.39,2.08),28,12)
        for s in (-1,1):
            self.oval('cheek',p(s*1.54,2.89,-.81),ax,(.86,.59,.7),16,8)
            self.oval('sclera',p(s*1.16,3.46,.13),ax,(.59,.2,.26),16,8)
            self.oval('eye',p(s*1.09,3.63,.13),ax,(.24,.13,.24),12,6)
            self.tube('brow',[p(s*.36,3.71,.62),p(s*1.28,3.55,.94),p(s*2.14,2.86,.71)],
                      [.19,.28,.06],12)
        self.loft('bridge',[(p(0,b,h),r*w,f*d) for b,h,w,d in
                  [(3.44,-1.26,.48,.45),(3.84,-1,.63,.69),(3.74,-.55,.46,.53),(3.42,.92,.28,.31)]],18)
        self.tube('smile',[p(-1,3.65,-1.98),p(0,3.89,-2.14),p(1,3.65,-1.91)],.14,12)


def build(j):
    return fitted(j,Bowman)


figure = build
