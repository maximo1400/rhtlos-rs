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
def joints(z,job): return {str(n):p.astype(float) for n,p in zip(z['names'],z[job]) if np.isfinite(p).all()}
def figure(J):
    m=Mesh();m.line=.32
    Z=A(0,0,1);hip=(J['hiL']+J['hiR'])/2;sh=(J['shL']+J['shR'])/2
    z=unit(sh-hip);y=unit(np.cross(z,J['shR']-J['shL']));x=np.cross(y,z)
    m.ref=(-z,x)
    m.at={}
    def at(u,v,w):return sh+x*u+y*v+z*w
    for side in 'LR':
        a,e,w,h,l,k,b,t=[J[i+side] for i in ('sh','el','wr','ha','hi','kn','an','to')]
        m.tube('hose',[l,lerp(l,k,.6),k,lerp(k,b,.62)],[2.32,2.13,1.86,1.83],12)
        m.tube('shoe',[lerp(k,b,f) for f in (.27,.29,.47,.48,.68,.9,1)],[3.26,3.44,3.32,2.32,2.19,1.87,1.9],12,dark=lambda t,a:-.21 if t<.34 else .13)
        foot=unit(t-b);sideaxis=unit(np.cross(foot,unit(k-b))) if abs(foot[2])>.55 else unit(np.cross(foot,Z));u=np.cross(sideaxis,foot)
        m.loft('shoe',[(b+foot*d+u*h_, -sideaxis*r*1.13,u*hh*1.13) for d,h_,r,hh in [(-2.4,.8,1.44,1.56),(0,1,2.04,1.98),(2,.73,1.76,1.35),(5.3,.47,1.86,1.23),(6.6,.46,1.28,.84),(8.7,.38,1.46,1.2)]],8)
        m.at['up'+side]=len(m.v)
        m.tube('sleeve',[lerp(a,e,.1),lerp(a,e,.4),e],[1.6,2.04,1.78],12)
        m.at['lo'+side]=len(m.v)
        m.tube('sleeve',[e,lerp(e,w,.25),w],[1.78,2.02,1.49],12)
        m.tube('belt',[lerp(e,w,.86),w],[1.52,1.43],12)
        m.at['ha'+side]=len(m.v)
        m.tube('hand',[w,lerp(w,h,.52),h],[1.43,1.83,1.39],8)
        m.at['end'+side]=len(m.v)
    from colors import kind
    B=kind=='b';C=kind=='c';H=np.linalg.norm(sh-hip)
    def coat(mat,rows):
        m.loft(mat,[(at(0,0,h),x*w,y*d) for h,w,d in rows],16)
    w=8.25 if B else 7.15 if C else 6.8
    def garment(i,a):return 'stripe' if B and i<2 and cos(6*a)>.73 else 'tab'
    m.loft('tab',[(at(0,0,h),x*r,y*d) for h,r,d in [(-H-4.2,w+.64,6.4),(-H-2,w+.3,6),(-H+3,w-.6,5.1),(-6,w+.1,5.6),(0,w,4.8)]],24,shape=lambda i,a:1+.045*sin(7*a+i*.43))
    coat('edge',[(-H-4.45,w+1.22,6.95),(-H-3.36,w+1.13,6.84)])
    for j in (-1,1):
        m.tube('edge',[at(j*(w+d+.31),0,h) for h,d in [(-H-4,.8),(-H+2,-.16),(-6,.42),(-2,.25)]],.62,6)
        m.tube('edge',[at(j*(w-.1),v,h) for v,h in [(-3,-3),(0,-7),(3,-3)]],.66,6)
    for j in (-1,1):
        m.tube('belt',[at(a,j*b,h) for a,b,h in [(-5,4.5,-3),(-2,5.65,-8),(1,5.6,-11),(4,4.5,-H+3)]],.72,6)
    coat('belt',[(-H+.25,w+.35,6.11),(-H+3.8,w+.18,5.87)])
    m.oval('brass',at(0,5.87,-H+2),(x,y,z),(1.43,.49,1.06),6,3)
    c=J['head'];f=unit(J['face']);r=unit(np.cross(f,z));u=np.cross(r,f)
    base=len(m.v)
    rings=[(at(0,0,h),x*rw,y*rd) for h,rw,rd in [(-4.5 if not B else -7,11.05,6.72),(-3.6,11.35,7.05),(-1.3,10.82,6.62),(.6,9.47,5.96),(2.45,6.17,4.87)]]+[(c-f*1.4-u*3,x*3.6,y*3.55)]
    m.loft('mantle',rings,24,closed=False,shape=lambda i,a:1+(.052*cos(7*a)+.018*sin(11*a))*(1-i/6),dark=lambda t,a:.32*(1-t)*max(0,cos(7*a))**3)
    count=(len(m.v)-base)//len(rings)
    for i in range(5*count):
        a=tau*(i%count)/count
        m.v[base+i]-=z*(1-i//count/5)*(1.75*abs(sin(a))**4+.6*sin(a*5)+.32*cos(9*a))
    m.tube('collar',[sh,c-u*4.3,c-u*3.84],[3.65,3.76,3.12],12)
    if kind=='a':m.oval('tie',at(0,6.5,-3.4),(x,y,z),(1.44,.69,1.31),8,4)
    m.at['head']=len(m.v)
    def head(mat,rows):m.loft(mat,[(c+f*(d+(.68 if mat=="skin" else 0))+u*j,r*rw,f*rd) for j,d,rw,rd in rows],12)
    head('skin',[(-3.85,1,1.42,1.77),(-2,1,2.58,2.66),(.6,.65,2.78,3.04),(2.74,.18,2.41,2.55),(3.68,0,1.4,1.32)])
    head('skin',[(-1.96,3.55,.54,.48),(-1,3.97,.71,.82),(.09,3.32,.4,.37)])
    for j in (-1,1):m.oval('eye',c+f*4.2+r*j*1.11-u*.3,(r,f,u),(.39,.32,.26),6,3)
    head('hair',[(-3.7,-1.72,2.61,2.18),(-1,-1.3,3.15,2.77),(1,-1,3,2.58)])
    head('hood',[(1.35,-.62,3.48,3.94),(2.27,-.44,3.65,4.02),(4,-.87,2.91,3.18),(4.67,-1.26,1.23,1.62)])
    head('rim',[(.91,-.65,3.62,4.05),(1.94,-.61,3.78,4.2)])
    m.at['rest']=len(m.v)
    R=J['haR'];mode=int(J.get('bowF',[0])[0])
    if mode<0:return m
    d=unit(J['bowU']-R) if mode else unit(x*.16-y*.72+z*.70)
    m.tube('wood',[R-d*8,R+4*d,R+15*d,R+23*d,R+24*d],[.57,.77,1.34,1.51,1.26],10)
    for j in (14,18,22):m.tube('band',[R+d*j,R+d*(j+1.22)],[1.64,1.64],10)
    return m
build=figure
