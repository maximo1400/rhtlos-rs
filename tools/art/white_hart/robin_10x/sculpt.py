"""Experimental White Hart sculpt in bank-pixel units, for an isolated bake."""
from math import sin, cos, pi, tau
import numpy as np
import base_robin as rig
import model as hart
from base_robin import unit, lerp, fine, curve


def stroke(m, mat, points, radii, n=5, sides=8, **kw):
    path = curve(points, n)
    rs = np.interp(np.linspace(0, len(points)-1, len(path)), range(len(points)), radii)
    m.tube(mat, path, rs, sides, **kw)


def face(m):
    c, f, u = m.hq
    x = unit(np.cross(f, u))
    axes = x, f, u
    def at(a,b,h):
        return c+x*a+f*b+u*h

    # Continuous cheek, orbital, muzzle and chin planes on the same skin.
    profile = [(-4.63,2,.38,.47),(-4.42,1.54,1.19,1.5),(-4,.93,1.85,2.28),
               (-3.15,.61,2.25,2.56),(-2.5,.46,2.51,2.79),(-1.18,.26,2.88,3.03),
               (-.72,.19,2.96,3.11),(.03,.15,2.88,3.02),(.85,.08,2.93,3.28),
               (1.9,0,2.93,3.22),(2.6,-.26,2.71,3.13)]
    rings = fine([(at(0,b,h),x*w,f*d) for h,b,w,d in profile], 7)
    start = len(m.v)
    count = m.loft('complexion', rings, 72)
    pts = np.array(m.v[start:start+count*len(rings)])
    a,b,h = ((pts-c) @ np.array(axes).T).T
    def bump(i,j,w,d):
        return np.exp(-((abs(a)-i)/w)**2-((h-j)/d)**2)
    relief = (.27*bump(1.75,-1.1,.71,.5)-.25*bump(1.18,-.23,.8,.49)
              +.19*bump(.94,.52,.87,.38)+.18*bump(0,-3.78,1,.43)
              +.18*bump(.42,-2.43,.63,.42)-.12*bump(0,-3.08,.8,.21)
              -.09*bump(1.42,-2.21,.22,.27))
    m.v[start:start+len(pts)] = list(pts + (relief*np.clip(b/2,0,1))[:,None]*f)
    m.loft('bridge', fine([(at(0,b,h),x*w,f*d) for h,b,w,d in [
        (-1.78,3.29,.18,.27),(-1.53,3.62,.44,.51),(-1.29,3.72,.48,.65),
        (-.92,3.54,.4,.58),(.12,3.13,.31,.45),(.76,3,.48,.31)]], 5), 26)
    for q in (-1,1):
        def dot(mat,a,b,h,w,d,r):
            m.oval(mat,at(q*a,b,h),axes,(w,d,r),14,9)
        def line(mat,pts,rs):
            stroke(m,mat,[at(q*a,b,h) for a,b,h in pts],rs)
        lift = .24 if q>0 else 0
        dot('complexion',.44,3.43,-1.47,.32,.4,.24)
        dot('smile',.39,3.75,-1.59,.15,.09,.076)
        dot('sclera',1.19,2.88,-.25,.72,.37,.34)
        dot('eye',1.11,3.17,-.215,.32,.17,.326)
        dot('white',1.11+q*.09,3.33,-.13,.077,.04,.079)
        line('hair',[(.48,3.1,-.23),(.92,3.32,.03),(1.42,3.25,.095),(1.98,2.66,-.12)],[.03,.102,.115,.022])
        line('complexion',[(.52,3.1,-.28),(1.06,3.21,-.56),(1.62,3.05,-.48),(1.96,2.62,-.1)],[.03,.089,.116,.03])
        line('hair',[(.32,3.36,.37),(.78,3.43,.54),(1.48,3.05,.72+lift),(2.29,2.17,.47)],[.06,.235,.218,.035])
        line('smile',[(0,3.45,-2.61),(.52,3.39,-2.59),(.98,3.09,-2.51),(1.45,2.67,-2.31+lift)],[.114,.122,.102,.045])
        line('cheek',[(0,3.35,-2.8),(.54,3.3,-2.76),(1.12,2.92,-2.52)],[.105,.112,.02])
        dot('complexion',2.97,.2,-.71,.52,.69,1.06)
        dot('cheek',3.36,.25,-.62,.17,.41,.63)
        line('complexion',[(3.28,.57,-1.03),(3.4,.67,-.25),(3.37,.22,.13),(3.31,-.3,-.27),(3.36,-.18,-1.17)],[.06,.14,.16,.115,.04])
    hair(m)


def hair(m):
    c,f,u = m.hq
    x = unit(np.cross(f,u))
    def at(a,b,h):
        return c+x*a+f*b+u*h
    m.loft('hair',fine([(at(0,b,h),x*w,f*d) for h,b,w,d in [
        (-3.8,-2,2,1.33),(-2.4,-1.96,2.86,2.14),(.25,-1.27,3,2.81),(2.3,-.7,3,3)]],5),24)
    for q in (-1,1):
        def line(mat,pts,rs):
            stroke(m,mat,[at(q*a,b,h) for a,b,h in pts],rs)
        # Swept locks split into tapering ribbons around the ear.
        for k in range(7):
            b = 2.03-.64*k
            a = 2.44+.82*sin(k*.53)
            if k in (2,3):
                b -= .46
                a -= .32
            line('lock' if k%3==0 else 'hair',
                 [(a*.83,b+.34,2.08),(a,b,.91),(a+.17,b-.66,-.17-.38*k),
                  (a-.04,b-1.53,-.76-.52*k),(a+.33,b-2.31,-.57-.48*k)],
                 [.34,.52,.47,.36,.023])
        line('lock',[(1.35,2.54,2.06),(2.28,2.14,1.22),(2.53,1.77,.18),(2.22,2.09,-.43)],[.26,.44,.28,.02])


def cap(m, extension=0.):
    c,f,u = m.hq
    x = unit(np.cross(f,u))
    def at(a,b,h):
        return c+x*a+f*b+u*h
    rings = fine([(at(0,b,h),x*w,f*d) for b,h,w,d in [
        (0,1.52,3.32,3.84),(0,2.7,3.26,3.73),(-.36,4,2.62,3.13),
        (-.78,4.78,1.51,2.29),(-1,5.03,.58,1.51),(-1,5.1,.07,.65)]],7)
    m.loft('hat',rings,54,shape=lambda i,a:1-.055*sin(pi*i/35)**2*(.5+.5*cos(5*a+.21*i))**5)
    def brim(a,t):
        b = cos(a)
        end = at(3.95*sin(a)*(1-.52*max(b,0)**3),b*(4.35+(1.35+extension)*max(b,0)**5),
                 2.85-1.25*b+.6*max(-b,0)**4)
        return lerp(at(3*sin(a),3.45*b,1.45),end,t)-u*t*(1-t)*(.94+.22*cos(9*a))
    angles = np.linspace(0,tau,193)
    for i,t in enumerate(np.linspace(0,1,21)):
        for j,a in enumerate(angles[:-1]):
            m.v.append(brim(a,t))
            m.t.append((sin(a),cos(a),t))
            m.d.append(.33*(1-t))
            m.w.append(.25)
            if i:
                k=len(m.v)-1
                l=k+1 if j<191 else k-191
                m.f.append((k-192,l-192,l,k))
                m.m.append('brim')
    for t,r,mat in [(1,.156,'gold'),(.84,.073,'fold')]:
        m.tube(mat,[brim(a,t) for a in angles],r,8,up=u)
    # The vane is made of overlapping swept barbs, with small breaks at the edge.
    def shaft(t):
        return at(3.48+.64*t,-7.65*t,2.61+9.84*t-6.23*t*t)
    m.tube('gold',[shaft(t) for t in np.linspace(0,1,45)],np.linspace(.16,.03,45),8)
    for q in (-1,1):
        for k,t in enumerate(np.linspace(.045,.95,34)):
            w = sin(pi*t)**.71*(1.25 if q>0 else 1.04)*(.72 if k in (11,24) else 1)
            normal = unit(f*(9.84-12.46*t)+u*7.65+x*5.6)
            pts = [shaft(t+s*.24*(1-t)**.57)+normal*q*w*sin(s*pi*.51)+x*.14*sin(pi*s)
                   for s in np.linspace(0,1,13)]
            m.tube('lining' if k%6==0 else 'feather',pts,
                   [(.21*(1-s**3)+.012,.155*(1-s*s)+.012) for s in np.linspace(0,1,13)],8,up=x)
    m.oval('gold',shaft(0),(x,f,u),(.69,.79,.77),20,12)
    m.oval('lining',shaft(0)+x*.52,(x,f,u),(.31,.47,.46),16,10)


def hands(m,j):
    across = unit(j['shR']-j['shL'])
    for s,q in [('L',-1),('R',1)]:
        el,wr,ha = (j[k+s] for k in ('el','wr','ha'))
        d = unit(lerp(unit(wr-el),unit(ha-wr),.6))
        out = q*unit(across-d*d.dot(across))
        f = np.cross(out,d)*q
        def at(a,b,h):
            return wr+f*a+out*b+d*h
        m.loft('hand',fine([(at(0,b,h),f*w,out*r) for h,b,w,r in [
            (-.42,0,1.1,.88),(.45,0,1.35,.93),(1.52,0,1.66,1.02),
            (2.32,-.04,1.61,.83),(2.78,-.12,1.32,.49)]],6),24)
        for i in range(4):
            a = 1.13-.752*i
            end = [4.34,4.53,4.28,3.88][i]
            r = [.426,.438,.402,.35][i]
            pts = [at(a*.9,.26,2),at(a,.32,2.66),at(a*1.04,.23,end-.81),
                   at(a*1.06,-.08,end-.31),at(a,-.59,end),at(a*.94,-.98,end-.12)]
            stroke(m,'hand',pts,[r*1.22,r*1.19,r,r*1.06,r*.9,.16],5,12)
            stroke(m,'complexion',[at(a*.45,.81,.57),at(a*.75,.91,1.64),at(a,.66,2.64)],
                   [.017,.09,.03],4,6)
            m.oval('cheek',at(a,-.69,end+.24),(f,out,d),(.235,.28,.085),10,6)
        stroke(m,'hand',[at(.85,-.21,.53),at(1.44,-.37,1.31),at(1.84,-.65,2.16),
                         at(1.66,-1.07,2.87),at(1.43,-1.23,3.18)],[.56,.75,.63,.48,.16],6,12)


class Tailored(rig.Mesh):
    """Keep the fitted section frames so trim follows the animated garment."""
    def loft(self,mat,rings,sides=20,closed=True,shape=None,dark=None,length=None):
        if mat=='hand' and not getattr(self,'finished',False):
            return
        if getattr(self,'finished',False):
            return super().loft(mat,rings,sides,closed,shape,dark,length)
        if mat=="fletch" and len(rings)==4:
            rings = fine(rings,10)
            sides = 12
            shape = lambda i,a: 1-.17*(sin(i*1.4+.75*cos(a))**8)
        if mat in ('mantle','tunic','skirt','hose','shaft','cuff','boot','bracer','quiver','band2'):
            divisions = 4 if len(rings)>10 else 6
            original = shape
            rings = fine(rings,divisions)
            def relief(i,a):
                t = i/(len(rings)-1)
                k = original(i/divisions,a) if original else 1
                if mat in ('mantle','tunic','skirt','hose'):
                    wave = 8*a+sin(3*a+5*t)+t*4
                    k += .025*sin(pi*t)*(cos(wave)-.6*cos(2*wave))
                    if mat=='hose':
                        k += .065*sin(5*pi*t)*sin(pi*t)-.043*sin(23*t+2*sin(a))**8
                elif mat in ('shaft','boot'):
                    k -= .052*sin(11*t+sin(2*a))**10*sin(pi*t)
                return k
            sides = max(sides,32)
            shape = relief
        start = len(self.v)
        n = super().loft(mat,rings,sides,closed,shape,dark,length)
        if mat in ('bracer','cuff','quiver','shaft','band2','belt','mantle','trim','staff','bow','bowhand','cape'):
            if not hasattr(self,'panels'):
                self.panels = []
            if mat=='cape':
                self.cape_start = len(self.f)-(len(rings)+1)*n
            self.panels.append((mat,start,len(rings),n))
        return n


def finish(m,j):
    m.finished = True
    hands(m,j)
    for mat,start,rows,n in m.panels:
        grid = np.array(m.v[start:start+rows*n]).reshape(rows,n,3)
        def row(t):
            return grid[round((rows-1)*t)]
        def binding(t,r,color):
            ring = row(t)
            m.tube(color,[*ring,ring[0]],r,6,closed=False)
        if mat=="cape":
            pleats(m,grid)
        if mat in ('cuff','quiver','bracer','belt','shaft'):
            for t in (.06,.94):
                binding(t,.084 if mat!='quiver' else .126,'leather' if mat!='bracer' else 'brass')
            if mat in ('quiver','bracer','cuff'):
                for pt in row(.46)[::n//8]:
                    outward = unit(pt-row(.46).mean(0))
                    m.tube('brass',[pt,pt+outward*.14,pt+outward*.19],[.146,.13,.04],8)
        if mat=='band2':
            for k in (1,n//2-1):
                m.tube('leather',grid[:,k],.082,6)
                for i in range(1,rows-4,8):
                    m.tube('linen',grid[i:i+5,k],.043,5)
        if mat=='mantle':
            binding(.045,.103,'fold')
            if rows>30:
                for k in range(0,n,8):
                    if sin(k*tau/n)>.55:
                        continue
                    stroke(m,'fold',[grid[i,(k+i//16)%n] for i in (2,13,28,39)],
                           [.025,.18,.13,.018],4,6)
        if mat=="staff" and rows==41:
            path = []
            for t in np.linspace(.39,.56,225):
                k = int((t-.39)*10*n/.17)%n
                i = int(40*t)
                path.append(lerp(grid[i,k],grid[i+1,k],40*t-i))
            m.tube("strap",path,.13,7)
        if mat in ('staff','bow','bowhand'):
            for t in (.08,.12,.88,.92):
                binding(t,.085,'brass')
        if mat=='trim':
            binding(.5,.067,'leather')
    # Concentric bezels, a cabochon and paired sprays on the cloak clasp.
    p = (j['shL']+j['shR'])/2
    u = unit(p-(j['hiL']+j['hiR'])/2)
    f = unit(np.cross(u,j['shR']-j['shL']))
    x = np.cross(f,u)
    c = p+f*5.54-u*.56
    for r,th,mat in [(.91,.13,'brass'),(.59,.076,'gold')]:
        m.tube(mat,[c+r*(x*cos(a)+u*sin(a)) for a in np.linspace(0,tau,57)],th,8,up=f)
    m.oval('lining',c,(x,f,u),(.51,.33,.51),18,10)
    for q in (-1,1):
        for k in range(6):
            t = k/5
            root = p+q*x*(1.42+5.52*t)+f*(5.15-1.36*t*t)-u*(.65+.19*sin(pi*t))
            tip = root+q*x*.89+u*(.63 if k%2 else -.73)-f*.22
            stroke(m,'gold',[root,lerp(root,tip,.56)+f*.1,tip],[.04,.24,.018],4,8)


def build(j, face_builder=face, costume=hart, brim_extension=0.):
    # Only the private modules loaded by the experiment are rebound.
    old = rig.Mesh,costume.sculpt_face,costume.cap
    try:
        rig.Mesh,costume.sculpt_face,costume.cap = Tailored,face_builder,lambda mesh: cap(mesh,brim_extension)
        m = costume.build(j)
        finish(m,j)
        return m
    finally:
        rig.Mesh,costume.sculpt_face,costume.cap = old


def pleats(m,grid):
    """Loft secondary flutes and a rolled hem over the stride-dependent cloak."""
    rows,n,_ = grid.shape
    first = m.cape_start
    last = first+(rows+1)*n
    del m.f[first:last],m.m[first:last]
    # Periodic Catmull-Rom along the circumference and down the back.
    a,b,d,e = (np.roll(grid,k,axis=1) for k in (1,0,-1,-2))
    mid = (9*(b+d)-a-e)/16
    sections = np.stack((grid,mid),axis=2).reshape(rows,2*n,3)
    sections = np.asarray(curve(list(sections),5))
    angles = np.arange(n*2)*tau/(n*2)
    for i,section in enumerate(sections):
        t = i/(len(sections)-1)
        axis = unit(section[n//2]-section[3*n//2])
        ripple = (.065+.17*t)*np.sin(12*angles+3*t+.52*np.sin(7*angles))
        section += ripple[:,None]*axis
        for k,(p,angle) in enumerate(zip(section,angles)):
            m.v.append(p)
            m.t.append((cos(angle),sin(angle),t))
            m.w.append(.32)
            m.d.append(.14*(1+cos(12*angle+3*t)))
            if i:
                l = len(m.v)-1
                r = l+1 if k<2*n-1 else l+1-2*n
                m.f.append((l-2*n,r-2*n,r,l))
                m.m.append('lining' if t>.8 or (t>.4 and sin(angle)>-.38) else 'cape')
    for k in (0,-1):
        idx = len(m.v)-2*n if k else len(m.v)-sections.size//3
        for i in range(1,2*n-1):
            m.f.append((idx,idx+i,idx+i+1))
            m.m.append('lining')
    for k,color in [(-1,'lining'),(-15,'gold')]:
        m.tube(color,[*sections[k],sections[k,0]],.123 if k==-1 else .071,6,closed=False)
