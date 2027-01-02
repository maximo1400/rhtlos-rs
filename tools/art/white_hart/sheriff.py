"""The Sheriff of Nottingham in his court robes. X right, Y forward, Z up."""
from math import sin, cos, pi, tau
import numpy as np
from base_officer import Mesh, unit, lerp
from human_head import head

allow_margin = True


def joints(z,key):
    j = dict(zip(z['names'],z[key].astype(float)))
    j['rest'] = key.split('_')[0] in ('0','1','2','3','4')
    return j


def portrait(m,j,x,y,z):
    o = j['chest']+9.38*z+.62*y
    yaw = np.clip(np.arctan2(j['face']@x,j['face']@y),-.85,.85)
    f = unit(y*cos(yaw)+x*sin(yaw)+.14*z)
    right = unit(np.cross(f,z))
    up = np.cross(right,f)
    pose = dict(head=o,hdf=o+f,hdu=o+up,neck=o-4.5*z-.44*y)
    head(m,pose,x,y,z)

    def p(w,d,h):
        return o+w*right+d*f+h*up
    # Receding hairline, swept temples and layered locks over the collar.
    m.oval('locks',p(0,-1.24,.35),(right,f,up),(3.64,3.6,4.55),36,16)
    for i in range(-10,11):
        a = i*.134
        w,d = sin(a),cos(a)
        m.tube('silver' if i%4==0 else 'locks',
               [p(w*.62,.65,4.44),p(w*2.47,-1.54*d,4.47),
                p(w*3.65,-1.07-3.35*d,2.84),p(w*3.88-.36,-1.24-3.71*d,.25),
                p(w*3.42+.26,-1.45-3.46*d,-2.2),p(w*4.42+.45*sin(i),-2-3.72*d,-4.8),
                p(w*5.22+.45*sin(i),-2.65-3.45*d,-6.08+1.25*sin(i))],
               [.24,.53,.68,.74,.81,.58,.045],9,up=right)
    for q in (-1,1):
        for i in range(10):
            a = i/9
            path = [p(q*(.1+2*a),1.85-a,4.19-.36*a),
                    p(q*(1.38+1.6*a),.55+a*.85,4.73-2.9*a),
                    p(q*(2.65+.81*a),-.95+a*2,3.74-4*a),
                    p(q*3.59,-2.5+2.3*a,1.55-4.25*a),
                    p(q*(3.36+.53*sin(i)),-3.74+2.65*a,-1.4-2.5*a),
                    p(q*(4.98+.7*cos(i)),-4.8+2.5*a,-4.05-1.63*a)]
            m.tube('silver' if i in (0,3,7,9) else 'locks',path,
                   [.12,.47,.62,.71,.64,.035],10,up=right)
        # Full sideburns narrow into a forked salt-and-pepper beard.
        for i in range(9):
            a = i/8
            m.tube('silver' if i%3==0 else 'beard',
                   [p(q*(.22+2.69*a),3.21-1.78*a,-2+2.5*a*a),
                    p(q*(.18+2.55*a),3.12-1.59*a,-2.94+1.1*a),
                    p(q*(.32+2*a),2.75-1.47*a,-4.13+.93*a),
                    p(q*(.25+1.96*a),2.21-1.45*a,-5.51+1.72*a+.22*sin(i))],
                   [.26,.59,.51,.03],9,up=right)
        m.tube('silver',[p(q*w,d,h) for w,d,h in
               [(0,3.76,-1.18),(.73,3.79,-1.27),(1.52,3.36,-1.61),(2.25,2.79,-2.24)]],
               [.12,.4,.32,.04],12,up=up)
        m.tube('locks',[p(q*w,d,h) for w,d,h in
               [(.2,3.56,.65),(1.12,3.48,1.07),(2.24,2.74,1.11)]],
               [.11,.27,.05],10,up=up)


def mantle(m,x,y,z,c):
    # The mantle opens at the throat. Each guard hair follows the shoulder slope.
    for q in (-1,1):
        m.oval('sable',c+q*x*6,(x,y,z),(6.26,4.74,2.06),32,12)
        for layer in range(3):
            for i in range(29):
                a = pi*(i+.33*layer)/29
                direction = q*x*sin(a)+y*cos(a)
                root = c+direction*3.5+q*x*1.1+z*(2.77-layer*1.28)
                tip = c+q*x*(1.42+11.28*sin(a))+y*7.23*cos(a)
                tip += z*(-.78-1.31*layer+.52*sin(i*4+layer))
                m.tube('frost' if (i+layer*2)%5==0 else 'sable',
                       [root,lerp(root,tip,.4)+z*1.37,lerp(root,tip,.75)+z*1.14,tip],
                       [.46,1.18,.89,.04],7,up=z)
    # Castle brooch with three merlons and an arched gate.
    p = c+7.5*y-.36*z
    m.tube('gold',[p-1.75*z,p-1.5*z,p+1.1*z],[(2.12,.59),(1.83,.52),(1.77,.5)],16,up=y)
    for k in (-1,0,1):
        m.tube('gold',[p+1.36*k*x+.96*z,p+1.36*k*x+2.04*z],.61,6,up=y)
    m.oval('lining',p+.49*y-.87*z,(x,y,z),(.51,.17,.83))


def build(j):
    m = Mesh()
    c,h = j['chest'],j['pelvis']
    z = unit(c-h)
    y = unit(np.cross(z,j['shR']-j['shL']))
    x = np.cross(y,z)
    axes = x,y,z
    rest = j['rest']
    for side,q in [('L',-1),('R',1)]:
        knee,ankle,toe = (j[name+side] for name in ('kn','an','to'))
        m.tube('boot',[lerp(knee,ankle,.48),ankle],[2.08,1.84],18,up=x)
        m.tube('boot',[ankle-1.5*y,ankle,toe-1.2*y,toe+.45*y],
               [(1.96,1.7),(2.21,2.33),(2.11,1.55),(1.35,1.1)],18,up=z)
    # Interpolate the skirt between the fitted legs, opening over the leading boot.
    hem = (j['anR']+j['anL'])/2+6.02*z
    stride = (j['anR']-j['anL'])@y
    def cloth(t,a):
        w = np.interp(t,[0,.57,.68,.91,1],[10.8,7.92,6.46,8.44,6.77])
        d = np.interp(t,[0,.57,.68,.91,1],[8,5.9,5.15,6.3,5.4])
        center = lerp(hem,h,t/.6) if t<.6 else lerp(h,c,(t-.6)/.4)
        fold = 1+(.044*cos(a*12)+.023*cos(21*a))*(1-.67*t)
        # Bend the hem around the leading shin without twisting the front panel.
        d += (1.4 if rest else 4.7*max(0,cos(a)))*max(0,1-t/.55)
        return center+fold*(x*w*sin(a)+y*d*cos(a))+y*.066*stride*sin(a)*(1-t)**2
    angles = np.linspace(0,tau,80,endpoint=False)
    m.grid([[cloth(t,a) for a in angles] for t in np.linspace(0,1,41)],
           lambda i,k:'braid' if i==1 else 'damask' if (i+k)%6==0 else 'wine',
           closed=True,caps=(1,1))
    for q in (-1,1):
        for a,r in [(.44,.32),(.57,.23)]:
            m.tube('braid',[cloth(t,q*a)+.1*y for t in np.linspace(.02,.69,26)],r,8,up=x)
    m.tube('braid',[cloth(t,0)+.11*y for t in np.linspace(.73,1,16)],.57,10,up=x)
    belt = h+5.25*z
    m.tube('belt',[belt-1.23*z,belt+1.23*z],[(7.34,6.06)]*2,32,up=y)
    m.tube('gold',[belt+6.12*y+x*w+z*d for w,d in
           [(-1.7,1.34),(1.7,1.34),(1.7,-1.34),(-1.7,-1.34),(-1.7,1.34)]],.34,8,up=y)
    # Velvet train, with the shoulders held by the brooch.
    cape = []
    for t in np.linspace(0,1,30):
        row = []
        for a in np.linspace(-1,1,64):
            angle = a*(pi-.25-1.14*t**.55-(0 if rest else .76*sin(pi*t)**.7))
            fold = cos(19*a+.5*t)
            center = lerp(c+z,hem-y*(4 if rest else 2.25)-z*1.2,t)
            row.append(center+(x*(10.95+2.8*t)*sin(angle)-y*(6.8+(1.8 if rest else 2.1)*t)*cos(angle))*(1+.075*fold)
                       +z*t*(.53*fold+.7*a*a))
        cape.append(row)
    m.sheet(cape,'velvet','lining','velvet',.47)
    mantle(m,x,y,z,c)
    portrait(m,j,x,y,z)
    for side,q in [('L',-1),('R',1)]:
        sh,el,hand = (j[name+side] for name in ('sh','el','ha'))
        if rest:
            el = c+q*x*9.7+y*1.4-z*8.7
            hand = c+10*y-z*(11.5+q*1.04)+q*x*.69
        wrist = hand+2.15*unit(el-hand)
        m.tube('wine',[sh,el],[3.47,2.72],20,up=x)
        m.tube('mail',[el,wrist],[2.61,1.85],24,up=x)
        m.tube('gold',[wrist,wrist+.69*unit(hand-wrist)],1.94,20,up=x)
        m.oval('skin',hand,axes,(1.67,1.65,1.72),16,9)
    if rest or j['swF'][0]>.5:
        guard,tip = (c+10*y-17*z,h+10*y-32*z) if rest else (hand+4*unit(j['swT']-hand),j['swT'])
        axis = unit(tip-guard)
        cross = unit(x-axis*(axis@x))
        m.tube('grip',[guard-axis*9,guard],.61,12,up=cross)
        m.oval('gold',guard-axis*9,axes,(1.16,)*3)
        m.tube('gold',[guard+cross*w+axis*.09*w*w for w in range(-4,5)],.52,10,up=y)
        m.tube('steel',[guard,lerp(guard,tip,.9),tip],[(1.25,.46),(.79,.29),(.04,.04)],4,up=np.cross(axis,cross),twist=0)
    else:
        m.tube('grip',[j['scA']+7*z,j['scA'],j['scB']],[.72,1.26,.62],12,up=x)
    return m


figure = build
