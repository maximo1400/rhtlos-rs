"""Marian in the White Hart costume, on her fitted gown and weapon tracks."""
import numpy as np
from base_marian import Mesh, build as rig, head as hood, joints, unit, lerp, up, sin, cos, tau


class Velvet(Mesh):
    def tube(self, mat, pts, rad, sides=6, *args, **kw):
        super().tube(mat, pts, rad, sides*3, *args, **kw)

    def sheet(self, P, out, inn, rim, th=.7, dark=0., rest=None):
        if out != 'cloak':
            return super().sheet(P,out,inn,rim,th,dark,rest)
        # A turned-down collar leaves the neck visible in the open costume.
        P = P.copy()
        if not self.closed:
            P[0] = lerp(P[0], P[2], .42) - self.spine*1.29
            P[1] = lerp(P[0], P[2], .6) + self.spine*.46
        cloth = up(up(P,2),2,1)
        super().sheet(cloth,out,lambda i,j:inn(i//2,j//2),'trim',th,
                      lambda i,j:dark(i//2,j//2),up(up(rest,2),2,1))
        # Embroidered stems follow the animated edges down to the hem.
        normal = unit(np.cross(np.gradient(cloth,axis=0),np.gradient(cloth,axis=1)))
        for k in (0,-1):
            self.tube('gold', cloth[:,k], .28, 4)
            j = 2 if k==0 else -3
            stem = cloth[:,j]+normal[:,j]*.19
            self.tube('trim',stem,.15,4)
            for i in range(6,len(stem)-2,6):
                end = cloth[i+2,j*2]+normal[i+2,j*2]*.27
                self.tube('gold',[stem[i],lerp(stem[i],end,.52),end],[.12,.45,.045],4)
        self.tube('trim',cloth[-1],.25,4)
        # A paired antler device follows the cloak even when it billows.
        def stitch(i,j):
            return cloth[i,j]+.32*normal[i,j]
        for sign in (-1,1):
            def embroider(points, width):
                self.tube('gold',up([stitch(i,24+sign*j) for i,j in points],2),width,5)
            embroider([(23,0),(21,2),(19,5),(16,7),(13,8),(10,8)],.31)
            embroider([(20,4),(18,3),(15,3)],.23)
            embroider([(17,6),(15,5),(13,5)],.24)
            embroider([(14,8),(12,10),(10,10)],.21)
        if not self.closed:
            # Gather long locks down the back, following the first cloth rows.
            for k in range(-2,3):
                path = [self.crown+self.side*k*.87, self.nape+self.side*k*1.2]
                for i in range(3,13-abs(k),2):
                    j = 24+3*k+round(sin(i*.73+k))
                    path.append(stitch(i,j)+normal[i,j]*.46)
                wave = up(path,3)
                r = np.interp(np.linspace(0,1,len(wave)),[0,.4,.8,1],[1.18,1.26,.89,.06])
                self.tube('hair',wave,r,8,self.side)
                self.tube('lock',wave-self.front*r[:,None]*.96,r*.15,4,self.side)


def original_head(m,axes,at,chest,neck,x,y,z):
    side,f,u=axes
    # Heart-shaped face with high cheeks, a fine chin and arched brows.
    rows = [(2.8,1.73,1.94,.24),(1.56,2.53,2.63,.38),(.45,2.6,2.69,.5),
            (-.27,2.52,2.51,.55),(-.91,2.56,2.61,.62),(-1.97,2.12,2.42,.77),
            (-2.94,1.44,1.94,1.02),(-3.46,.81,1.14,1.52)]
    m.grid(up([[at(w*cos(a),b+d*sin(a),h) for a in np.arange(32)*tau/32]
               for h,w,d,b in rows],2),'skin',0.,True,(1,1))
    m.tube('bridge',[at(0,2.95,.27),at(0,3.26,-.81),at(0,3.54,-1.34),
                     at(0,3.18,-1.54)],[.17,.34,.45,.27],8,side)
    m.tube('lip',[at(-.94,2.99,-1.98),at(0,3.17,-2.19),at(.86,3,-2.08)],
           [.06,.21,.07],6)
    m.oval('hair',at(0,-1.13,.44),axes,(3.33,3.32,4.13),24,12)
    for q in (-1,1):
        m.oval('sclera',at(q*1.11,2.82,-.23),axes,(.69,.31,.31),12,5)
        m.oval('eye',at(q*1.02,3.09,-.21),axes,(.29,.19,.34),10,5)
        m.tube('hair',[at(q*.44,3,.03),at(q*1.19,3.08,.1),at(q*1.92,2.43,.29)],
               [.09,.155,.05],6)
        m.tube('hair',[at(q*.44,3.17,.68),at(q*1.32,2.99,1.09),at(q*2,2.46,.91)],
               [.11,.25,.07],6)
        m.oval('gold',at(q*2.73,.41,-1.72),axes,(.38,.34,.59),8,5)
        # Long waves fall from a side part onto the fitted shoulder.
        for k in range(3):
            end = chest+x*q*(3.3+k*.62)+y*(3.74-k*1.69)-z*(6.1-1.4*k)
            path = [at(-.64,1.35-k,3.8),at(1.4*q,2.26-k,3.45),
                    at(2.83*q,1.65-k*1.51,1.99),at(3.26*q,.83-k*1.41,-.38),
                    at(3.46*q,1.22-k*1.45,-2.65),neck+x*q*3.83+y*(2.65-1.74*k),
                    lerp(neck,end,.67)+x*q*1.55+y*.94,end]
            wave = up(path,3)
            widths = np.interp(np.arange(len(wave)),np.arange(8)*3,[.72,1.26,1.1,.83,1,1.3,1.07,.06])
            m.tube('hair',wave,widths,8,side)
            m.tube('lock',wave+(side*q*.65+f*.73)*widths[:,None],widths*.17,4,side)


def portrait(m,j,x,y,z,draw_head=original_head):
    m.closed = 'shut' in j
    m.spine = z
    if m.closed:
        return hood(m,j,x,y,z)
    o = j['head']
    f = unit(j['hdf']-o)
    side = unit(np.cross(f,j['hdu']-o))
    u = np.cross(side,f)
    o = o + u*.88 + f*.45
    axes = side,f,u
    m.crown, m.nape = o-f*2.6+u*1.82, o-f*3.18-u*1.71
    m.side, m.front = side, f
    def at(a,b,c):
        return o + a*side + b*f + c*u

    neck = j['neck']
    chest = j['chest']
    m.tube('skin',[chest+y*.6,neck+y*.55,at(0,-.28,-1.82)],
           [(1.93,1.72),(1.37,1.36),(1.38,1.33)],10,y)
    draw_head(m,axes,at,chest,neck,x,y,z)
    for q in (-1,1):
        sh,el,wr = [j[a+('R' if q>0 else 'L')] for a in ('sh','el','wr')]
        arm = unit(el-sh)
        m.tube('linen',[sh-x*q*.86,sh,sh+arm*1.23,lerp(sh,el,.55),el,lerp(el,wr,.2)],
               [1.35,2.02,2.21,1.82,1.62,1.78],10,y)
        # A gathered sleeve head covers the join between mantle and linen.
        m.tube('cloak',[sh+arm*t-x*q*offset for t,offset in
                        [(-1.91,1.22),(-1.58,.88),(-.88,.58),(.15,.32),
                         (1.04,.1),(1.95,0),(2.43,0)]],
               [1.04,1.74,2.14,2.47,2.46,2.32,2.13],14,y)
        m.tube('gold',[sh+arm*2.21,sh+arm*2.55],[2.34,2.21],10,y)
        m.tube('arm',[lerp(el,wr,t) for t in (.16,.27,.66,.94)],[1.8,1.68,1.32,1.18],8,y)
        for t,r in ((.22,1.81),(.88,1.26)):
            m.tube('trim',[lerp(el,wr,t-.03),lerp(el,wr,t+.03)],r,6,y)
        path = [chest+x*q*a+y*b+z*c for a,b,c in
                [(3.8,1.52,.85),(3.05,3.32,-.2),(1.92,4.34,-1.04),(0,4.67,-2.02)]]
        m.tube('gold',up(path,3),.29,6)
    m.oval('gold',chest+y*4.73-z*2.03,(x,y,z),(1.05,.54,1.26),12,6)
    m.oval('phial',chest+y*5.19-z*2.03,(x,y,z),(.68,.29,.87),10,5)


def build(j):
    return rig(j,mesh_type=Velvet,sculpt=portrait)


figure = build
