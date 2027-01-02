"""White Hart Stuteley, fitted to the hammer and rope tracks."""
from math import sin, cos, tau
import numpy as np
from base_stuteley import Mesh, build as fitted, joints as fitted_joints, lerp, unit


def joints(z,key):
    j = fitted_joints(z,key)
    # Several actions share the same kneel. The fitted rear boot sometimes
    # folds up toward the knee instead of resting on the toe.
    knee,ankle,toe = j['knR'],j['anR'],j['toR']
    if knee[2] < 8 and ankle[2] < 5 and knee[1]-ankle[1] > 8 and toe[2] > ankle[2]+1:
        up = np.array([0.,0.,1.])
        back = unit((ankle-knee)*[1,1,0])
        # Set the lowest point of the rounded toe on the ground.
        tilt = .32
        height = 8.15*cos(tilt)-(.86-.28*1.21)*sin(tilt)
        rise = height-knee[2]
        reach = np.sqrt(np.dot(ankle-knee,ankle-knee)-rise*rise)
        j['anR'] = knee + reach*back + rise*up
        j['toR'] = j['anR'] + np.linalg.norm(toe-ankle)*(sin(tilt)*back-cos(tilt)*up)
    if key.startswith('3_'):
        # Relax the standing pose, keeping the left hand in front of the pouch.
        side = unit(j['shR']-j['shL'])
        forward = unit(np.cross(j['chest']-j['pelvis'],side))
        for s,sign in [('L',-1),('R',1)]:
            j['el'+s] = j['el'+s]-side*sign*1.43+forward*.42
            for part in ('wr','ha'):
                j[part+s] = j[part+s]-side*sign*(2.85 if s=='R' else .91)+forward*1.14
    if not j['gear'][0]:
        return j
    # The fitted head sometimes points through the little-finger side
    # of the grip. Keep the handle on the thumb side through draw and guard.
    grip = lerp(j['wrR'],j['haR'],.56)
    arm = unit(j['wrR']-j['elR'])
    up = unit(j['chest']-j['pelvis'])
    forward = unit(np.cross(up,j['shR']-j['shL']))
    axis = unit(j['hammer']-grip)
    if axis@up < .25 and axis@forward < .55:
        axis = unit(up-.08*forward+.14*axis)
        # Bring the guard in toward the body to clear the frame edge.
        for key in ('wrR','haR'):
            j[key] = j[key]-forward*1.45
        grip = lerp(j['wrR'],j['haR'],.56)
        arm = unit(j['wrR']-j['elR'])
    else:
        axis = unit(axis+.27*up)
    # Straighten the wrist without losing the forward reach of the blow.
    axis = unit(axis-arm*np.clip(axis@arm-.55,0,.4))
    face = forward-.46*up
    face = unit(face-axis*(face@axis))
    j['hammer'] = grip+axis*7.45
    j['edge'] = j['hammer']+face*3
    return j


class Outlaw(Mesh):
    def loft(self, mat, rings, sides=20, **kw):
        if mat in ('hose','sleeve','hood','band','hand','boot','cuff','shoe','belt','pouch','sole'):
            sides *= 4
        if mat == 'hood' and len(rings) == 3:
            # The upper sleeve starts inside the shoulder cape.
            rings = [(p,a*r,b*r) for (p,a,b),r in zip(rings,(.44,.78,.93))]
        if mat == 'shoe':
            rings = [(p,a,b*1.21) for p,a,b in rings]
        if mat == 'skirt':
            if 'move' not in kw:
                p,a,b = rings[-1]
                rings[-1] = (p,a*.54,b*.41)
            sides = 96
            kw['paint'] = lambda i,a: 'stripe' if sin(a) > -.4 and cos(12*a) > .15 else 'back'
            kw['shape'] = lambda i,a: 1+.025*cos(12*a)
        if mat == 'sleeve':
            kw['shape'] = lambda i,a: 1+.045*sin(5*a+i)
        if mat in ('metal','beltmetal'):
            # A squared working face and a brass collar at the eye.
            sides = 24
            kw['shape'] = lambda i,a: (cos(a)**8+sin(a)**8)**(-.125)
            kw['paint'] = lambda i,a: 'brass' if i == 2 else mat
        super().loft(mat,rings,sides,**kw)

    def costume(self,J,x,y,z,u,v):
        c,p = J['chest'],J['pelvis']
        self.line = .15
        # A short scalloped shoulder cape, cut clear of the elbows.
        def edge(i,a):
            return z*((1-i/10)*(.52*cos(6*a)-1.45*max(0,-sin(a))**3)
                      -1.51*max(0,sin(a))**3*(i/10)**2)
        self.loft('cape',[(c+z*(h-.72)-y*.44,x*w,y*d) for h,w,d in
            [(-4.48,9.12,5.76),(-4.05,9.16,5.85),(-3.65,9.03,5.8),(-3,9.07,5.67),
             (-2,8.73,5.42),(-1,7.85,5.15),(-.2,7.27,4.96),(.4,6.4,4.66),
             (.9,5.43,4.22),(1.37,4.6,3.9),(1.56,3.1,3.08)]],64,
            shape=lambda i,a:1+.047*cos(9*a)*(1-i/11),move=edge,
            paint=lambda i,a:'lace' if i==2 else 'cape')
        for s in (-1,1):
            self.tube('leather',[c+x*s*.92+y*4.86-z*3.4,p+u*s*.85+v*4.5+z*3],.44,12)
        for i in range(3):
            b = lerp(c+y*5,p+v*4.7,.36+i*.14)
            self.tube('lace',[b-x*1.22+z*.43,b+y*.15,b+x*1.22-z*.43],.19,10)
        # Pinned oak leaves and a round boss at the throat.
        b = c+y*5.3-z*2.65
        self.oval('brass',b,(x,y,z),(1.19,.42,1.17),24,10)
        self.oval('belt',b+y*.37,(x,y,z),(.65,.21,.65),16,8)
        for s in (-1,1):
            for i in range(3):
                o = b+x*s*(1.5+.82*i)+z*(.51+.51*i)-y*(.32+.48*i)
                self.tube('gold',[o-z*.52,o,o+x*s*.42+z*.45],[.03,.36,.03],10)
        buckle = p+v*4.98+z*2.42
        self.tube('brass',[buckle+u*a+z*h for a,h in
                  [(-1.28,-.94),(1.28,-.94),(1.28,.94),(-1.28,.94),(-1.28,-.94)]],.27,12)
        # Three turns of rope tucked behind the belt pouch.
        for i in range(3):
            loop = p-u*(5.68+.41*i)+v*(3.9-.35*i)-z*.95
            self.tube('lace',[loop+u*1.57*cos(a)+z*3.46*sin(a)+v*.39*cos(a)
                              for a in np.linspace(0,tau,45)],.27,12)
        for s in 'LR':
            # Folds gather just above the bracer and the turned boot top.
            k,a = J['kn'+s],J['an'+s]
            self.tube('cuff',[lerp(k,a,t) for t in (.21,.235,.27,.31,.36,.4,.46)],
                      [2.16,2.44,2.5,2.34,2.32,2.16,2.15],8,
                      shape=lambda i,r:1+.044*sin(5*r+i*.54))
            e,w,g = (J[key+s] for key in ('el','wr','ha'))
            sh = J['sh'+s]
            self.tube('sleeve',[lerp(sh,e,t) for t in (.58,.66,.72,.8,.86,.9,.94,1)],
                      [2.04,2.39,2.46,2.22,2.43,2.36,2.22,1.94],12)
            self.tube('sleeve',[lerp(e,w,t) for t in (0,.1,.15,.2,.28,.37,.41,.46,.52,.55)],
                      [1.95,2.12,2.03,2.15,2.21,2.07,2.26,2.3,2.04,1.93],12)
            self.tube('leather',[lerp(e,w,t) for t in (.53,.59,.89,.96)],[1.96,2,1.69,1.55],20)
            self.tube('brass',[lerp(e,w,t) for t in (.59,.65)],2.04,16)
            for t in (.68,.78,.88):
                self.oval('brass',lerp(e,w,t)+y*1.76,(x,y,z),(.28,.24,.28),10,6)
            if s == 'R' and J['gear'][0]:
                grip = lerp(w,g,.56)
                shaft = unit(J['hammer']-grip)
                front = unit(J['edge']-J['hammer'])
                side = np.cross(shaft,front)
                self.oval('hand',grip,(side,front,shaft),(1.53,1.39,1.87),18,10)
                for offset in (-1.24,-.43,.38,1.19):
                    self.tube('hand',[grip+shaft*offset+1.19*(side*cos(a)+front*sin(a))
                                      for a in np.linspace(-.42,2.65,8)],.47,8)
                self.tube('hand',[grip+shaft*1.5-side,grip+shaft*1.3+front*1.14-side,
                                  grip+shaft*.65+front*1.57],[.64,.57,.41],10)
                continue
            d = unit(g-w)
            side = unit(np.cross(d,y))
            for i in range(4):
                o = g+side*(i-1.5)*.59
                self.tube('hand',[o-d,o,o+d*(.81-.12*abs(i-1.5))],[.47,.45,.27],10)
        for s in (-1,1):
            self.tube('hood',[c+s*x*a+y*b+z*(d-.04-.92*max(0,b/4.55)) for a,b,d in
                      [(0,-4,1.8),(2,-3.8,1.71),(3.74,-2.59,1.45),
                       (4.37,-1,1.18),(4.22,.93,.76),(3.2,2.86,.03),(1.16,4.55,-1.98)]],
                      [.86,1.03,1.07,.96,.85,.68,.42],14)
        self.portrait(J,c,z)

    def portrait(self,J,c,up):
        h = J['head']-up*.63
        f = unit(J['hdf']-h)
        x = unit(np.cross(f,J['hdu']-h))
        z = np.cross(x,f)
        f,z = f*cos(.16)+z*sin(.16),z*cos(.16)-f*sin(.16)
        def at(a,b,d):
            return h+x*a+f*(b+.38)+z*(d+.54)
        ax = x,f,z
        self.line = .09
        self.tube('throat',[c-up*1.7,c,lerp(c,at(0,0,-1),.55),at(0,0,-1)],[3.56,2.94,2.14,2],28)
        self.ref = (z,x)
        self.draw_head(ax,at)

    def draw_head(self,ax,at):
        x,f,z = ax
        self.oval('complexion',at(0,0,.17),ax,(2.93,3.31,4.05),48,20)
        self.oval('complexion',at(0,1,-1.93),ax,(2.44,2.49,2.03),40,14)
        self.oval('beard',at(0,2.09,-3.29),ax,(1.64,1.36,1.44),24,10)
        for i in range(-3,4):
            a = i*.38
            self.tube('lock' if i%2 else 'beard',
                      [at(a,3.19,-2.77),at(a,3.34,-3.42),at(a*.8,3.03,-4.07),
                       at(a*.43,3.02,-5.09+.6*abs(a))],[.12,.36,.29,.025],14)
        # Auburn waves sweep back from the receding temples.
        for i,a in enumerate(np.linspace(2.6,tau+.54,24)):
            dx,dy = cos(a),sin(a)
            self.tube('hair' if i%3 else 'lock',
                [at(dx*w,dy*d+off,hgt+.18*sin(i*2)) for w,d,off,hgt in
                 [(2,2.45,.25,2.6),(2.87,3.06,.1,2.33),(3.34,3.41,-.25,1.6),
                  (3.51,3.6,-.57,.74),(3.46,3.32,-.97,-.39),(4.46,3.5,-1.58,-.33)]],
                [.18,.66,.8,.72,.47,.05],14)
        for s in (-1,1):
            for i in range(6):
                b = 1.45-.63*i
                self.tube('lock' if i%2 else 'hair',
                          [at(s*w,b+off,d-.12*i) for w,off,d in
                           [(2.02,0,2.91),(2.77,.08,2.53),(3.4,-.32,2.1),
                            (3.92,-.97,1.67),(4.28,-1.7,1.88)]],
                          [.12,.46,.55,.39,.025],14)
            self.oval('cheek',at(s*2.89,.55,-.61),ax,(.55,.66,1.01),14,8)
            self.oval('cheek',at(s*1.57,2.36,-.95),ax,(.89,.68,.75),16,8)
            self.oval('sclera',at(s*1.15,3.06,.12),ax,(.63,.22,.27),16,8)
            self.oval('eye',at(s*1.06,3.24,.13),ax,(.25,.17,.25),12,6)
            self.tube('brow',[at(s*.33,3.35,.52),at(s*1.33,3.12,.91),at(s*2.31,2.22,.68)],
                      [.18,.33,.07],14)
            self.tube('beard',[at(0,3.72,-1.55),at(s*.91,3.51,-1.7),at(s*1.75,2.93,-1.96),
                      at(s*2.22,2.59,-1.82)],[.23,.39,.28,.04],14)
        self.loft('bridge',[(at(0,b,d),x*w,f*r) for b,d,w,r in
            [(3,-1.37,.41,.44),(3.54,-1,.71,.74),(3.48,-.57,.56,.64),(3.1,.89,.33,.38)]],24)
        self.tube('smile',[at(-1,3.26,-2.29),at(0,3.58,-2.37),at(1,3.26,-2.16)],.14,12)


def build(J):
    return fitted(J,Outlaw)


figure = build
