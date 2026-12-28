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
        m.tube('shoe',[lerp(k,b,f) for f in (.46,.48,.61,.63,.68,.9,1)],[2.46,2.63,2.73,1.79,1.69,1.55,1.52],12,dark=lambda t,a:-.21 if t<.34 else .13)
        foot=unit(t-b);sideaxis=unit(np.cross(foot,unit(k-b))) if abs(foot[2])>.55 else unit(np.cross(foot,Z));u=np.cross(sideaxis,foot)
        m.loft('shoe',[(b+foot*d+u*h_, -sideaxis*r,u*hh) for d,h_,r,hh in [(-2.4,.8,1.44,1.56),(0,1,1.82,1.67),(2,.73,1.76,1.35),(5.3,.47,1.64,.98),(6.6,.46,1.28,.84),(7.5,.47,1.2,.81)]],8)
        m.at['up'+side]=len(m.v)
        m.tube('sleeve',[a,lerp(a,e,.4),e],[1.91,1.89,1.57],12)
        m.at['lo'+side]=len(m.v)
        m.tube('sleeve',[e,lerp(e,w,.55)],[1.57,1.72],12)
        m.tube('mantle',[lerp(e,w,.36),lerp(e,w,.46),w],[2.1,2.3,1.85],12)
        m.tube('belt',[lerp(e,w,.92),lerp(e,w,1.02)],[1.9,1.8],12)
        m.at['ha'+side]=len(m.v)
        m.tube('hand',[w,lerp(w,h,.52),h],[1.08,1.4,1.03],8)
        m.at['end'+side]=len(m.v)
    from colors import kind
    B=kind=='b';C=kind=='c';H=np.linalg.norm(sh-hip)
    def coat(mat,rows):
        m.loft(mat,[(at(0,0,h),x*w,y*d) for h,w,d in rows],16)
    w=8.25 if B else 7.8 if C else 6.8
    def garment(i,a):return 'stripe' if B and i<2 and cos(6*a)>.73 else 'tab'
    m.loft(garment,[(at(0,0,h),x*r,y*d) for h,r,d in [(-H-6,w+1,6.4),(-H-2,w+.3,6),(-H+3,w-.6,5.1),(-6,w+.1,5.6),(0,w,4.8)]],24,shape=lambda i,a:1+.045*sin(7*a+i*.43))
    coat('belt',[(-H+.6,w+.1,5.97),(-H+3.3,w,5.74)])
    m.oval('brass',at(0,5.87,-H+2),(x,y,z),(1.43,.49,1.06),6,3)
    c=J['head'];f=unit(J['face']+.12*Z-.83*(J['face']@z)*z);r=unit(np.cross(f,z));u=np.cross(r,f)
    base=len(m.v)
    rings=[(at(0,0,h),x*rw,y*rd) for h,rw,rd in [(-4.25 if not B else -7,10.3,6.25),(-2.6,10.84,6.4),(-1.3,10.82,6.62),(.6,9.47,5.96),(2.45,6.17,4.87)]]+[(c-f*1.4-u*3,x*3.6,y*3.55)]
    m.loft('mantle',rings,24,closed=False,shape=lambda i,a:1+(.052*cos(7*a)+.018*sin(11*a))*(1-i/6),dark=lambda t,a:.32*(1-t)*max(0,cos(7*a))**3)
    for i in range(len(m.v)-base):
        n=(len(m.v)-base)//6;a=tau*(i%n)/n
        m.v[base+i]-=z*(1-i//n/5)*(1.21*abs(sin(a))**4+.6*sin(a*5)+.32*cos(9*a))
    m.tube('mantle',[sh,c-u*2.6],[2.3,2.3],10)
    if kind=='a':m.oval('tab',c-u*5.5+f*2.7,(r,f,u),(1.7,1.3,1.6),10,6);[m.oval('tie',c-u*5.4+f*2.75+r*j*1.8,(r,f,u),(.55,1.3,1.6),8,4) for j in (-1,1)]
    m.at['head']=len(m.v)
    def head(mat,rows,**kw):m.loft(mat,[(c+f*d+u*j,r*rw,f*rd) for j,d,rw,rd in rows],12,**kw)
    head('skin',[(-3.85,1,1.42,1.77),(-2,1,2.58,2.66),(.6,.65,2.78,3.04),(2.74,.18,2.41,2.55),(3.68,0,1.4,1.32)],dark=lambda t,a:.62*min(1,t*1.5))
    head('skin',[(-1.96,3.55,.54,.48),(-1,3.97,.71,.82),(.09,3.32,.4,.37)],dark=lambda t,a:.35)
    for j in (-1,1):m.oval('eye',c+f*3.52+r*j*1.11-u*.3,(r,f,u),(.39,.32,.26),6,3)
    head('hair',[(-4.6,-1.6,2.75,2.55),(-1.6,-1.2,3.16,2.99),(1.4,-.87,3.06,2.96),(3.1,-1.4,2.2,2.12)])
    if not C:
        if B:head('hood',[(.4,0,3.42,3.72),(1.9,-.21,3.83,4.1),(3.7,-.73,3,3.25),(4.6,-1.58,1.72,2.02)])
        else:
            cap=[(1.2,0,3.3,3.5,.5),(.7,0,4.05,4.1,.92),(1.3,0,4.3,4.25,.86),(2.2,-.1,4.15,4.15,.6),(3.1,-.3,3.6,3.7,.3),(3.9,-.5,2.5,2.7,.08),(4.25,-.5,.9,1,0)]
            m.loft('hood',[(c+f*d+u*h,r*w,f*q+u*.15) for h,d,w,q,e in cap],24,shape=lambda i,a:1+cap[i][4]*max(0,sin(a))**4)
    m.at['rest']=len(m.v)
    L,R=J['haL'],J['haR'];mode=int(J['bowF'][0])
    if B:
        d=unit(R-L);base=R-d*28;tip=R+d*20
        m.tube('wood',[base,R,tip],[.77,.96,.89],8)
        axis=unit(np.cross(d,y))
        for j in [-1,1]:
            m.tube('helm',[tip-d,tip+axis*2*j+2*d,tip+axis*2*j+9*d],[.67,.65,.16],6)
    elif C:
        d=unit(J['bowU']-R) if mode else unit(x*.16-y*.72+z*.70)
        m.tube('wood',[R-d*7,R+5*d,R+17*d,R+24*d],[.96,1.18,2.11,2.3],9)
        for j in (16,21):m.tube('belt',[R+d*j,R+d*(j+1.25)],[2.32,2.32],8)
    else:
        a,b=at(5,-5,-11),at(-5,-6,4.5);d=unit(b-a)
        m.tube('case',[a,b],[1.83,2.39],8)
        for i in range(3):
            v=b+x*(i-1)*1.25;end=v+d*(7.6+i*.76)
            m.tube('wood',[v,end],.26,6);m.tube('feather',[end-d*2.9,end],[.84,.54],6)
        bow=[at(9-16*t,-5.6-1.45*sin(pi*t),-22+37*t) for t in np.linspace(0,1,13)]
        if mode==3:
            mid=(L+R)*.5
            m.tube('rope',[(1-t)*R+t*L+4*t*(1-t)*(y*6-Z*4) for t in np.linspace(0,1,10)],.51,6)
            m.tube('rope',[R,R-Z*3,R-Z*5+x*2],.58,6)
        if mode==2:
            g,U,V=J['bowG'],J['bowU'],J['bowD']
            bow=[g+(U-V)*.5*t+((U+V)*.5-g)*t*t for t in np.linspace(-1,1,13)]
        else:
            normal=unit(-x+.39*y+.24*z);o=L+normal*1.8+z*(-5.5 if J["pelvis"][2]>40 and (L-sh)@z>10 else 4.85)
            if mode==3:normal=unit(-x-.28*y);o=L+normal*1.8-2.8*y-2*Z
            ax=unit(np.cross(z,normal));up=np.cross(normal,ax)
            def panel(i,a):
                if i==0:return 'shield'
                if i==1:return 'rim'
                return 'ochre' if cos(a*4+.36*i)>.6 else 'panel'
            m.loft(panel,[(o+normal*t,ax*rw,up*rw) for t,rw in [(0,7.72),(.6,8.12),(1.27,7.75),(2,5.45),(2.35,2.1)]],20)
            m.tube('rim',[o+normal*2.28,o+normal*3.18],[1.81,1.03],8)
            if mode==1:
                d=unit(J['arrT']-R);h=unit(np.cross(d,x))
                m.tube('wood',[R-d*3,R+d*1.7],.58,8)
                m.tube('belt',[R+d*1.5-h*2.6,R+d*1.5+h*2.6],.54,6)
                m.tube('blade',[R+d*1.7,R+d*20,R+d*26],[.77,.55,.11],6)
        g=at(-6.6,0,-H+2);e=unit(-y*.64-z*.78-x*.05)
        m.tube('belt',[g,g+e*19,g+e*23],[1.18,1,.58],8)
        if mode!=1:m.tube('wood',[g,g-e*5],.66,6)
        m.tube('wood',bow,[.38+.24*sin(i*pi/12) for i in range(13)],6)
        m.tube('string',[bow[0],J['bowK'] if mode==2 else (bow[0]+bow[-1])/2,bow[-1]],.14,5)
    return m
build=figure
