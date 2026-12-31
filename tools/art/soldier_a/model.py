"""The swordsman with shield (Soldier A00-A05), built round the fitted joints in the manner of Robin's model.py. x right, y forward, z up; 1 = one original pixel.
One geometry for all six; bake.py holds the colours of each."""
from math import cos,sin,pi,tau,radians
import numpy as np
A=lambda *v:np.array(v,float)
def unit(v): return v/max(np.linalg.norm(v),1e-9)
def lerp(a,b,t): return a+(b-a)*t
# Flat faces round a part. A face, not a corner, looks to the side and to the front.
FACES={'mail':6,'hood':6,'plate':6,'helm':8,'tab':8,'stripe':8,'hem':8,'belt':8,'garter':6,'shoe':6,'sole':4,'hand':4,'scab':4,'grip':4,'guard':4}
def flat(n,a): return 1.03*(pi/n/sin(pi/n)*cos(pi/n))**.0*(1+.35/n)*cos(pi/n)**.6/cos((a+pi/n)%(tau/n)-pi/n)
class Mesh:
    def __init__(s): s.v=[];s.f=[];s.m=[];s.t=[];s.d=[];s.w=[];s.k=0;s.line=.45   # d: painted shade, 0..1; w: width of the dark outline; line: the width in use
    def loft(s,mat,rings,sides=20,closed=True,shape=None,dark=None,length=None,base=None):
        n0=len(s.v);s.k+=1;far=0;o=s.k*17.3;F=FACES.get(base or ('tab' if callable(mat) else mat))
        if F: sides=2*F*max(1,round(sides/(2*F)))
        for i,(p,x,y) in enumerate(rings):
            rr=max(np.linalg.norm(x),np.linalg.norm(y));far+=np.linalg.norm(p-rings[i-1][0]) if i else 0
            for j in range(sides):
                a=tau*j/sides;k=(shape(i,a) if shape else 1)*(flat(F,a) if F else 1)
                s.v.append(p+x*cos(a)*k+y*sin(a)*k);s.t.append((o+rr*cos(a),rr*sin(a),far if length is None else length*i/(len(rings)-1)));s.d.append(dark(i/(len(rings)-1),a) if dark else 0.);s.w.append(s.line)
                if i: b=n0+i*sides;l,r=b+j,b+(j+1)%sides;s.f.append((l-sides,r-sides,r,l));s.m.append(mat(i-1,(j+.5)/sides*tau) if callable(mat) else mat)
        if closed:
            for r0,rev in ((n0,1),(n0+(len(rings)-1)*sides,0)):
                c=len(s.v);s.v.append(np.mean(s.v[r0:r0+sides],0));s.t.append(tuple(np.mean(s.t[r0:r0+sides],0)));s.d.append(s.d[r0]);s.w.append(s.line)
                for j in range(sides):
                    q=(r0+j,r0+(j+1)%sides,c);s.f.append(q[::-1] if rev else q);s.m.append((mat(0 if rev else len(rings)-2,0.) if callable(mat) else mat))
    def frame(s,z):
        """The side axis of a part along z: that of the body (ref: axis, side) turned the shortest way, so folds and texture never jump between frames."""
        a,v=s.ref;h=a+z;k=1+a.dot(z)
        if k<1e-3: h=np.cross(a,v);x=v
        else: x=v-h*h.dot(v)/k+2*a.dot(v)*z
        x=x-z*x.dot(z);return unit(x)
    def oval(s,mat,p,ax,r,sides=16,n=8):
        x,y,z=ax
        s.loft(mat,[(p-z*r[2]*cos(pi*i/n),x*r[0]*max(sin(pi*i/n),.02),y*r[1]*max(sin(pi*i/n),.02)) for i in range(n+1)],sides)
    def tube(s,mat,pts,rad,sides=12,flat=None,up=None,shape=None,**kw):
        pts=[np.asarray(p,float) for p in pts];R=[];x=None
        for i,p in enumerate(pts):
            z=unit(pts[min(i+1,len(pts)-1)]-pts[max(i-1,0)])
            x=unit(np.cross(up,z)) if up is not None else s.frame(z) if x is None else unit(x-z*x.dot(z))
            y=np.cross(z,x);r=rad[i] if hasattr(rad,'__len__') else rad
            rx,ry=(r if hasattr(r,'__len__') else (r,r));R.append((p,x*rx,y*ry))
        s.loft(mat,R,sides,shape=shape,**kw)
def curve(pts,n):
    """Catmull-Rom through pts."""
    P=[2*pts[0]-pts[1],*pts,2*pts[-1]-pts[-2]];o=[]
    for i in range(1,len(P)-2):
        for k in range(n):
            t=k/n;a,b,c,d=P[i-1:i+3];o.append(.5*(2*b+(c-a)*t+(2*a-5*b+4*c-d)*t*t+(3*b-a-3*c+d)*t**3))
    return o+[P[-2]]
def straight(R,n):
    """As fine, but with straight edges from ring to ring."""
    return [tuple(lerp(a,b,k/n) for a,b in zip(r,q)) for r,q in zip(R,R[1:]) for k in range(n)]+[R[-1]]
def fine(R,n):
    """More rings between the given ones, for folds."""
    return list(zip(*(curve([r[i] for r in R],n) for i in range(3))))
def crease(v): return (1-abs(sin(v)))**3   # a narrow valley at every multiple of pi
def smooth(a,b,x): x=min(max((x-a)/(b-a),0),1);return x*x*(3-2*x)
TOP=11.4;CV=.012   # the shield: its corners' height, and how it bends
_V=(-15.3,-14,-12,-9,-6,-3,0,6,12.5);_H=(0,1.55,3.2,5.4,7.0,8.0,8.5,8.75,8.75)
def heater(v): return float(np.interp(v,_V,_H))
def arch(u): return TOP+.75*(1-(u/8.75)**2)
FINE=False   # True: the shield's front in small faces, the lion and the rim as materials of their own (for people/paint.py)
_E=None
def fine(m,P):
    global _E
    if _E is None:
        from PIL import Image;from pathlib import Path;_E=np.asarray(Image.open(Path(__file__).resolve().parent/'emblem.png').convert('RGB').resize((704,1024)))
    k=[i for i,x in enumerate(m.m) if x!='shield'];m.f=[m.f[i] for i in k];m.m=[m.m[i] for i in k];K,R=42,64;n0=len(m.v);vs=np.linspace(TOP,_V[0]+.05,R+1)
    for i,v in enumerate(vs):
        h=max(heater(v),.05)
        for j in range(K+1): a=h*(2*j/K-1);w=v+.75*(1-(a/8.75)**2)*max(0,1-i/12);m.v.append(P(a,w,.45));m.t.append((a,w,0));m.d.append(0.);m.w.append(.38)
    for i in range(R):
        for j in range(K):
            b=n0+i*(K+1)+j;a,v=np.mean([m.t[q][:2] for q in (b,b+K+1,b+K+2,b+1)],0);e=_E[int(np.clip((15-v)*32,0,1023)),int(np.clip((a+11)*32,0,703))]
            m.f.append((b,b+K+1,b+K+2,b+1));m.m.append('lion' if e[0]>127 else 'lione' if e[2]>127 else 'shedge' if e[1]>127 else 'shield')
def shield(m,c,u,n):
    """Flat faces, bent about its long axis. The painted front has its own place (u,v) as texture."""
    r=np.cross(u,n);P=lambda a,v,o:c+r*a+u*v+n*(o-CV*a*a)
    vs=[TOP,8.5,6,3]+list(_V[6::-1]);K=8;old=m.line
    def side(o,rev,mat,shrink):
        n0=len(m.v)
        for v in vs:
            h=max(heater(v),.05)-shrink
            for k in range(K+1):
                a=h*(2*k/K-1);v_=arch(a) if v==TOP else v;m.v.append(P(a,v_,o));m.t.append((a,v_,0));m.d.append(0.);m.w.append(.38)
        for i in range(len(vs)-1):
            for k in range(K):
                b=n0+i*(K+1)+k;q=(b,b+K+1,b+K+2,b+1);m.f.append(q[::-1] if rev else q);m.m.append(mat)
        return n0
    f=side(.45,False,'shield',0);fine(m,P) if FINE else 0;b=side(-.45,True,'shback',0);R=len(vs)
    ring=[k for k in range(K+1)]+[i*(K+1)+K for i in range(1,R)]+[(R-1)*(K+1)+k for k in range(K-1,-1,-1)]+[i*(K+1) for i in range(R-2,0,-1)]
    for p,q in zip(ring,ring[1:]+ring[:1]): m.f.append((f+p,f+q,b+q,b+p));m.m.append('shedge')
    m.line=.2
    return P
def build(J, mesh_type=Mesh, width=1., detail=1, stripes=(4,5,13,14)):
    m=mesh_type();up=A(0,0,1);mid=lambda a:(J[a+'L']+J[a+'R'])/2
    hips,sh,be=mid('hi'),mid('sh'),J['be'];px=unit(J['hiR']-J['hiL']);cx=unit(J['shR']-J['shL']);H=np.linalg.norm(sh-hips)
    ax=lambda t:hips*(1-t)*(1-2*t)+4*be*t*(1-t)+sh*t*(2*t-1);tn=lambda t:unit(hips*(4*t-3)+be*(4-8*t)+sh*(4*t-1))
    def ring(t,w,d,off=0,ext=0):
        z=tn(min(max(t,0),1));x=unit(lerp(px,cx,min(max(t,0),1)));y=unit(np.cross(z,x));x=np.cross(y,z);c=ax(min(t,1))+(z*(t-1)*H if t>1 else 0);return (c+y*off,x*w*width,y*d)
    sp=unit(sh-hips);m.ref=(-sp,unit(px-sp*px.dot(sp)))
    # Legs: mail, a plate on the knee, a black band under it, pointed shoes
    for s in 'LR':
        h,k,a,t=J['hi'+s],J['kn'+s],J['an'+s].copy(),J['to'+s].copy();shin=unit(k-a)
        fu=up if a[2]<5 and abs(unit(t-a)[2])<.6 else unit(np.cross(np.cross(t-a,shin),t-a));v=t-a;foot=unit(v-fu*v.dot(fu)*.3);a=a+fu*1.
        q=[lerp(u,v_,i/4) for u,v_ in zip([h,lerp(h,k,.5),k,lerp(k,a,.42)],[lerp(h,k,.5),k,lerp(k,a,.42),lerp(k,a,.95)]) for i in range(4)]+[lerp(k,a,.95)]
        r=np.interp(np.linspace(0,1,len(q)),[0,.25,.5,.72,1],[2.75,2.25,1.8,1.85,1.25])
        m.tube('mail',q,[(x,x*1.02) for x in r],18,dark=lambda t,a:.2*smooth(.75,1,t))
        kd=unit(k-lerp(h,a,.5)+np.cross(sp,px)*.5);kd=unit(kd-shin*kd.dot(shin));kx=np.cross(kd,shin)
        m.oval('plate',k+kd*.8+shin*.2,(kx,kd,shin),(1.4,1.45,1.6),8,4)
        m.tube('garter',[lerp(k,a,.155),lerp(k,a,.235)],[2.02,2.02],12)
        fz=unit(np.cross(np.cross(foot,fu),foot));side=np.cross(foot,fz);heel=a-foot*1.6-fz*1.4
        L=[(-.2,1.,.8,.3),(.6,1.5,1.6,.45),(2.2,1.6,1.7,.6),(4.6,1.75,1.25,.2),(7.3,1.35,.85,-.1),(9.4,.75,.5,-.25),(10.3,.3,.3,-.3)]
        m.loft('shoe',[(heel+foot*y+fz*(z+.5),side*w,fz*hh) for y,w,hh,z in L],12)
    # Tabard: one coat from the neck to the hem. Below the hips it lies round both thighs (the hull of two circles).
    top=[(1.11,3.3,3.0,.2),(1.085,6.6,3.5,.1),(1.03,8.2,4.1,0),(.90,7.75,4.7,.1),(.76,7.15,4.95,.2),(.63,6.9,5.0,.2),(.60,6.85,5.0,.2),(.47,6.7,4.9,.2),(.44,6.7,4.9,.2),(.3,6.55,4.8,.1),(.14,6.6,4.9,0),(.0,6.7,5.0,0)]
    R=[ring(*t) for t in top];SB=(4,8)   # stripe between rings
    S=40*detail;dz=unit(lerp(-sp,-up,.35));rows=[]   # rows[i][j] points
    fo=lambda i,a:1.-.022*(crease(3*a+.3+i*.15)+.7*crease(2*a+1.3-i*.2))
    for i,(p,x,y) in enumerate(R):
        rows.append([p+x*cos(a)*flat(8,a)*fo(i,a)+y*sin(a)*flat(8,a)*fo(i,a) for a in (tau*j/S for j in range(S))])
    th=lambda s,f:lerp(J['hi'+s],J['kn'+s],f)
    for n,(f,rad) in enumerate(((.13,5.3),(.26,5.2),(.27,5.25),(.43,5.25),(.44,4.95),(.525,4.95))):
        d=unit(sum(unit(J['kn'+s]-J['hi'+s]) for s in 'LR')+dz*1.2);x=unit(px-d*px.dot(d));y=unit(np.cross(x,d));cs=[th(s,f) for s in 'LR'];row=[]
        c0=(cs[0]+cs[1])/2
        for j in range(S):
            a=tau*j/S;D=x*cos(a)+y*sin(a);w=1/(1+np.exp(np.clip((cs[0]-cs[1]).dot(D)/.7,-30,30)));k=flat(8,a)*fo(9+n,a)*1.
            row.append(lerp(cs[0],cs[1],w)+D*rad*width*k*(1-.13*abs(sin(a))**2*(1-abs(w-.5)*2)))
        rows.append(row)
    n0=len(m.v);far=0
    for i,row in enumerate(rows):
        far+=np.linalg.norm(np.mean(row,0)-np.mean(rows[i-1],0)) if i else 0
        for j,p in enumerate(row):
            a=tau*j/S;m.v.append(p);m.t.append((60+6.5*cos(a),5*sin(a),far));m.d.append(.16*crease(3*a+.3+i*.15)+(.08 if i>=16 else 0)+(.14 if 8<=i<=11 else .08 if i in(6,7) else 0)+(.42 if i in(4,6) else 0)-.32*max(0,.15-sin(a)));m.w.append(.45)
    mats=lambda i:'stripe' if i in stripes else 'hem' if i>=15 else 'tab'
    for i in range(1,len(rows)):
        for j in range(S):
            b=n0+i*S;l,r=b+j,b+(j+1)%S;m.f.append((l-S,l,r,r-S));m.m.append(mats(i-1))
    for r0,rev in ((n0,0),(n0+(len(rows)-1)*S,1)):
        c=len(m.v);m.v.append(np.mean(m.v[r0:r0+S],0));m.t.append(m.t[r0]);m.d.append(.6);m.w.append(.45)
        for j in range(S): q=(r0+j,r0+(j+1)%S,c);m.f.append(q[::-1] if rev else q);m.m.append('tab' if not rev else 'hem')
    # Two belts: one level, one slung to the scabbard
    for t,tl in ((.30,0.),(.17,.075)):
        q=[]
        for e,w in ((-.026,1.0),(-.02,1.045),(.026,1.045),(.032,1.0)):
            c,x,y=ring(t+e,6.55,4.95,.1);q.append((c,(x+unit(sp)*0+sp*H*tl*1.)*w,y*w))
        m.loft('belt',q,32)
    b=ring(.30,1,1,.1);m.oval('brass',b[0]+b[2]*5.05,(b[1],b[2],sp),(.9,.35,.85),8,4)
    # Arms: mail to the wrist, a small plate on the elbow
    m.ref=(-sp,unit(cx-sp*cx.dot(sp)))
    for s,q in (('L',-1),('R',1)):
        a,e,w,h=J['sh'+s],J['el'+s],J['wr'+s],J['ha'+s]
        P=[lerp(a,e,-.02),lerp(a,e,.35),lerp(a,e,.7),e,lerp(e,w,.35),lerp(e,w,.7),w]
        m.tube('mail',P,[1.85,1.9,1.7,1.6,1.65,1.45,1.25],12,dark=lambda t,a:.12*crease(t*9+.5*sin(a)))
        m.tube('tab',[a-cx*q*2.6+sp*.35,a-cx*q*.6+sp*.75,a+cx*q*.35+sp*.35,lerp(a,e,.2)+cx*q*.2],[2.1,2.2,2.2,2.1],16)
        ed=unit(e-lerp(a,w,.5)+cx*q*.01);z=unit(w-a);ed=unit(ed-z*ed.dot(z));m.oval('plate',e+ed*.75,(np.cross(ed,z),ed,z),(1.05,1.05,1.2),8,4)
        d=unit(lerp(unit(w-e),unit(h-w),.5));sd=unit(cx*q-d*d.dot(cx*q));f=np.cross(sd,d)*q;pc=w+d*1.2
        m.tube('garter',[w-d*.35,w+d*.25],[1.42,1.42],10)
        m.oval('hand',pc,(f,sd,d),(1.45,1.0,1.65),10,5)
        if (s=='R' and J.get('swF',A(0))[0]>.5) or s=='L':   # a fist
            for i in range(4): o=pc+f*(.95-.62*i)+d*.9;m.tube('hand',[o-sd*.2,o+d*.8-sd*.7,o+d*.1-sd*1.5],[.6,.62,.5],8)
        else:
            for i in range(4): o=pc+f*(.9-.6*i)+d*.9;e_=o+d*(2.1-.25*abs(i-1.3))-sd*(.4+.12*i);m.tube('hand',[o,lerp(o,e_,.55)+sd*.12,e_],[.66,.62,.5],8)
        o=pc+f*1.-d*.3;m.tube('hand',[o,o+f*.7+d*.7,o+f*.8+d*1.6],[.8,.74,.55],8)
        if s=='L': nl=len(m.v)
    # Nothing of the body or the shield arm comes through the shield
    if 'shC' in J:
        n=unit(J['shN']);u=J['shU']-J['shC'];u=unit(u-n*u.dot(n));r=np.cross(u,n);V=np.array(m.v[:nl]);q=V-J['shC'];a,b,o=q@r,q@u,q@n+CV*(q@r)**2
        k=(o>-.75)&(o<5)&(b<TOP+1)&(b>-15.5)&(abs(a)<np.interp(b,_V,_H)+.6);V[k]-=np.outer(o[k]+.75,n);m.v[:nl]=list(V)
    # Head: mail hood on the shoulders, face, pointed cap
    c=J['hd'];f=unit(J['hf']-c);hz=J['hu']-c;hz=unit(hz-f*hz.dot(f));hx=np.cross(f,hz);at=lambda i,j,k:c+hx*i+f*j+hz*k;oa=(hx,f,hz)
    nk=ring(1.08,1,1,.3)
    m.tube('hood',[ring(1.05,1,1)[0],lerp(ring(1.05,1,1)[0],at(0,-.6,-3),.4),lerp(ring(1.05,1,1)[0],at(0,-.6,-3),.75),at(0,-.6,-2.2)],[(2.8,2.9),(2.4,2.7),(2.3,2.7),(2.4,2.8)],20,up=f,dark=lambda t,a:.12*crease(3*a)+.05)
    m.line=.3
    m.loft('hood',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((-.9,-4.,2.5,2.4),(-1.,-2.5,2.6,2.5),(-1.1,-.5,2.65,2.45),(-1.1,.9,2.5,2.35))],16)
    m.loft('skin',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((1.6,-3.6,.9,.9),(1.4,-2.9,1.7,1.9),(1.1,-1.6,2.1,2.5),(.9,0,2.3,2.7),(.7,1.,2.2,2.6))],16)
    m.loft('skin',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((3.4,.4,.3,.35),(3.75,-.5,.4,.5),(3.8,-1.05,.5,.5),(3.3,-1.35,.4,.3))],8)
    for q in (-1,1): m.oval('eye',at(q*1.,3.42,-.05),oa,(.42,.3,.3),8,4)
    m.oval('lip',at(0,3.05,-2.2),oa,(.6,.35,.2),8,4)
    # the hood round the face: an open arch
    n0=len(m.v);N=14
    for r_,(gr,dp) in enumerate(((1.,1.7),(1.1,1.2),(1.1,-.2),(.9,-1.6))):
        for j in range(N+1):
            a=-.25*pi+1.5*pi*j/N;y=dp+(.5 if r_<2 else 0)*sin(a);m.v.append(at(2.75*gr*cos(a),y,-.6+3.3*gr*sin(a)*(1. if sin(a)>0 else 1.35)));m.t.append((130+3*cos(a),y,3*sin(a)));m.d.append(.3*(r_==0));m.w.append(.35)
            if r_ and j: b=n0+r_*(N+1)+j;m.f.append((b-N-2,b-1,b,b-N-1));m.m.append('hood')
    m.line=.42
    m.loft('helm',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((-.25,.35,2.7,3.45),(-.25,.5,2.8,3.55),(-.25,1.05,2.8,3.55),(-.25,1.2,2.65,3.4),(-.35,2.35,2.4,3.15),(-.5,3.5,1.75,2.4),(-.6,4.4,.85,1.3),(-.65,4.85,.2,.3))],24,dark=lambda t,a:.12*(1-t))
    m.tube('helm',[at(0,3.2,.4),at(0,2.9,2.),at(0,1.95,3.5),at(0,.4,4.6)],[(.42,.3),(.4,.35),(.34,.35),(.2,.3)],8,up=hx)   # the ridge
    # Scabbard, shield, sword
    a,b=J['scA'],J['scB'];d=unit(b-a);sx=unit(np.cross(d,cx if abs(d.dot(cx))<.8 else up));sy=np.cross(d,sx)
    m.loft('scab',[(lerp(a,b,t),sx*w,sy*h) for t,w,h in ((0,1.15,.6),(.02,1.25,.7),(.5,1.1,.62),(.93,.95,.55),(1,.45,.35))],8);m.tube('brass',[lerp(a,b,.93),lerp(a,b,1.01)],[.9,.5],8);m.tube('brass',[lerp(a,b,0),lerp(a,b,.05)],[1.05,1.05],8)
    m.line=.35;out=J.get('swF',A(0))[0]>.5
    if not out: g,tip=a+d*1.,b
    else: g,tip=J['swG'],J['swT']
    d=unit(tip-g);side=J.get('swS');sx=unit(np.cross(d,up if abs(d[2])<.95 else cx)) if side is None else unit(side-d*side.dot(d));sy=np.cross(d,sx)
    o=g if out else g-d*2.6   # g: the middle of the grip
    m.tube('grip',[o-d*1.9,o,o+d*1.9],[.62,.7,.6],8);m.oval('guard',o-d*2.5,(sx,sy,d),(.95,.7,.9),8,4)
    m.loft('guard',[(o+d*1.9+sx*x,d*.45,sy*.5) for x in (-3.6,-1.2,1.2,3.6)],8)
    if out:
        m.line=.3;L=np.linalg.norm(tip-o);m.loft('blade',[(o+d*l,sx*w,sy*t) for l,w,t in ((2.2,.8,.3),(L*.5,.7,.28),(L-2.2,.55,.24),(L,.1,.1))],4)
    if 'shC' in J:
        n=unit(J['shN']);u=J['shU']-J['shC'];u=unit(u-n*u.dot(n));P=shield(m,J['shC'],u,n)
        for v in (-1.6,2.6): m.tube('strap',[P(-3.4,v,-.6),P(-1.6,v,-2.9),P(1.6,v,-2.9),P(3.4,v,-.6)],[(.7,.25)]*4,8,up=u)
    return m
def joints(z,job): return {str(n):p.astype(float) for n,p in zip(z['names'],z[job]) if np.isfinite(p).all()}
figure=build
