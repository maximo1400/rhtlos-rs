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
        m.tube('hose',[l,lerp(l,k,.6),k,lerp(k,b,.62)],[2.66,2.42,2.09,1.98],12)
        m.tube('shoe',[lerp(k,b,f) for f in (.46,.48,.61,.63,.68,.9,1)],[2.46,2.63,2.73,1.79,1.69,1.55,1.52],12,dark=lambda t,a:-.21 if t<.34 else .13)
        foot=unit(t-b);sideaxis=unit(np.cross(foot,unit(k-b))) if abs(foot[2])>.55 else unit(np.cross(foot,Z));u=np.cross(sideaxis,foot)
        m.loft('shoe',[(b+foot*d+u*h_, -sideaxis*r,u*hh) for d,h_,r,hh in [(-2.4,.8,1.44,1.56),(0,1,1.82,1.67),(2,.73,1.76,1.35),(5.3,.47,1.64,.98),(6.6,.46,1.28,.84),(9.06,.42,1.39,.88)]],8)
        m.at['up'+side]=len(m.v)
        m.tube('mantle',[a,lerp(a,e,.43),lerp(a,e,.63)],[2.38,2.69,2.38],12)
        m.tube('sleeve',[lerp(a,e,.54),e],[2.08,1.88],12)
        m.at['lo'+side]=len(m.v)
        m.tube('sleeve',[e,lerp(e,w,.25),w],[1.87,1.99,1.48],12)
        m.tube('belt',[lerp(e,w,.86),w],[1.52,1.43],12)
        m.at['ha'+side]=len(m.v)
        m.tube('hand',[w,lerp(w,h,.52),h],[1.26,1.64,1.18],8)
        m.at['end'+side]=len(m.v)
    kind="b"
    B=kind=='b';C=kind=='c';H=np.linalg.norm(sh-hip)
    def coat(mat,rows):
        m.loft(mat,[(at(0,0,h),x*w,y*d) for h,w,d in rows],16)
    w=7.91 if B else 7.8 if C else 6.8
    def garment(i,a):return 'stripe' if B and (i<2 or sin(a)<-.1) and cos(8*a)>.76 else 'tab'
    m.loft(garment if m.loft.__name__=='loft' else 'tab',[(at(0,0,h),x*r,y*d) for h,r,d in [(-H-7.44,w+1.1,6.35),(-H-2,w+.3,6),(-H+3,w-.6,5.1),(-6,w+.1,5.6),(0,w,4.8)]],48,shape=lambda i,a:1+.045*sin(7*a+i*.43))
    coat('belt',[(-H+.6,w+.1,5.97),(-H+3.3,w,5.74)])
    m.oval('brass',at(0,5.87,-H+2),(x,y,z),(1.43,.49,1.06),6,3)
    c=J['head'];f=unit(J['face']);r=unit(np.cross(f,z));u=np.cross(r,f)
    base=len(m.v)
    rings=[(at(0,0,h),x*rw,y*rd) for h,rw,rd in [(-5.1,11.68,7.05),(-3.6,11.57,6.98),(-1.3,11.19,6.68),(.6,9.31,5.83),(2.45,6.15,4.77)]]+[(c-f*1.4-u*3,x*3.6,y*3.55)]
    m.loft('mantle',rings,24,closed=False,shape=lambda i,a:1+(.052*cos(7*a)+.018*sin(11*a))*(1-i/6),dark=lambda t,a:.32*(1-t)*max(0,cos(7*a))**3)
    for i in range(5*24 if m.loft.__name__=="loft" else 0):
        a=tau*(i%24)/24
        m.v[base+i]-=z*(1-i//24/5)*(1.23*abs(sin(a))**4+.6*sin(a*5)+.32*cos(9*a))
    m.tube('mantle' if kind=='b' else 'skin',[sh,c-u*2],[2.3,2.3],10)
    if kind=='a':m.oval('tie',at(0,6.5,-3.4),(x,y,z),(1.44,.69,1.31),8,4)
    m.at['head']=len(m.v)
    def head(mat,rows):m.loft(mat,[(c+f*d+u*j,r*rw,f*rd) for j,d,rw,rd in rows],12)
    head('skin',[(-3.85,1,1.42,1.77),(-2,1,2.58,2.66),(.6,.65,2.78,3.04),(2.74,.18,2.41,2.55),(3.68,0,1.4,1.32)])
    head('skin',[(-1.96,3.55,.54,.48),(-1,3.97,.71,.82),(.09,3.32,.4,.37)])
    for j in (-1,1):m.oval('eye',c+f*3.52+r*j*1.11-u*.3,(r,f,u),(.39,.32,.26),6,3)
    head('hair',[(-4.6,-1.6,2.75,2.55),(-1.6,-1.2,3.16,2.99),(1.4,-.87,3.06,2.96),(3.1,-1.4,2.2,2.12)])
    head('cap',[(.42,.5,3.59,4.25),(1.42,.45,3.95,4.54),(3.59,-.49,3.05,3.54),(4.03,-1.39,1.95,2.22)])
    m.at['rest']=len(m.v)
    if 'shaft' in J and np.linalg.norm(J['shaft'])>.5:
        g,d,r=J['center'],J['shaft'],J['roll']
        tip=g+19*d
        m.tube('wood',[g-19*d,g,tip],[.74,.86,.77],8)
        m.tube('socket',[tip-2*d,tip+d],[.97,.91],8)
        for j in (-1,1):
            m.tube('steel',[tip,tip+r*2.21*j+d*2.7,tip+r*2.28*j+d*10,tip+r*2.25*j+d*12.1],[.71,.61,.42,.08],6)
    return m

body=figure
def figure(J):
    mode=int(J.get('cloak',[0])[0])
    if not mode:return body(J)
    from extra import cloak
    return cloak(Mesh() if mode==1 else body(J),mode)
build=figure
