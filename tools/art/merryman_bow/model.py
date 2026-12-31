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
def figure(J,mesh_type=Mesh):
    m=mesh_type();m.line=.32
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
        m.tube('sleeve',[e,lerp(e,w,.25),w],[1.57,1.77,1.34],12)
        m.tube('belt',[lerp(e,w,.86),w],[1.52,1.43],12)
        m.at['ha'+side]=len(m.v)
        m.tube('hand',[w,lerp(w,h,.52),h],[1.08,1.4,1.03],8)
        m.at['end'+side]=len(m.v)
    def coat(mat,rows):
        if mat=='tab':
            rows=[tuple((1-t)*p+t*q for p,q in zip(a,b)) for a,b in zip(rows,rows[1:]) for t in np.linspace(0,1,max(1,round(b[0]-a[0])),endpoint=False)]+rows[-1:]
        m.loft(mat,[(at(0,0,h),x*w,y*d) for h,w,d in rows],24)
    H=np.linalg.norm(sh-hip)
    coat('tab',[(-H-6.2,7.02,5.7),(-H,6.7,5.32),(-10,4.86,3.99),(-4,6.18,4.72),(0,7.1,4.1),(1,4,3)])
    coat('belt',[(-13,5.95,4.9),(-11,5.65,4.61)])
    if hasattr(m,'costume'):
        m.costume(J,at,x,y,z)
    else:
        m.loft('mantle',[(sh-z*4.1,x*10.13,y*5.7-z*1.45),(sh-z*2.2,x*9.4,y*5.75-z*1.2),(sh+z*.7,x*7.7,y*5.24-z*.6),(sh+z*3.7,x*4.44,y*4.29),(sh+z*5+y,x*3.25,y*3)],16)
        m.at['head']=len(m.v)
        c=J['head'];f=unit(J['face']);r=unit(np.cross(f,z));u=np.cross(r,f)
        def head(mat,rows):m.loft(mat,[(c+f*d+u*j,r*w,f*l) for j,d,w,l in rows],12)
        head('hood',[(-6.7,-1.4,4.7,4.04),(-3,-1.14,3.81,3.85),(.2,-.41,3.7,4.27),(2.55,.19,3.03,3.84),(4,.44,1.44,2.01),(4.22,.35,.31,.46)])
        head('skin',[(-3.32,2.85,1.47,1.52),(-1.64,2.5,2.14,2.0),(.6,2.2,2.05,1.95),(1.52,2.3,1.54,1.68)])
        head('skin',[(-1.61,4.17,.48,.39),(-.91,4.41,.48,.66),(.04,4,.36,.33)])
        for i in [-1,1]:m.oval('eye',c+r*i*.96+f*4.39-u*.23,(r,f,u),(.34,.3,.17),6,3)
        m.tube('hood',[c-f*2.4,c-f*5-u*1.8,c-f*6-u*5],[2.45,1.59,.52])
    m.at['rest']=len(m.v)
    if J['bowF'][2]<0:
        m.tube('staff',[lerp(J['bowD'],J['bowU'],t) for t in np.linspace(0,1,25)],[.75+.05*sin(i*1.72) for i in range(25)],8)
        return m
    m.tube('case',[at(-6.2,-2.8,1),at(-3.8,-4.7,-3),at(0,-5.1,-7),at(4.9,-2.9,-13)],[(.95,.35)]*4,8,up=y)
    # Crossed case and bow. The string runs behind the stave in profile.
    a,b=at(-5,-5,-11),at(5,-6,4.5);d=unit(b-a)
    m.tube('case',[a,b],[1.71,2.37],8)
    for t in (.04,.92):m.tube('wood',[lerp(a,b,t),lerp(a,b,t+.075)],[1.94+.6*t]*2,8)
    m.line=.11
    for i in range(4):
        v=b+x*((i%2)-.5)*1.82+y*((i//2)-.5)*1.71;end=v+d*(8.4+.53*i)
        m.tube('wood',[v,end],[.3,.24],6)
        m.tube('feather',[end-d*2.7,end-d*.4,end],[.32,.79,.45],6)
    if J.get('bowF',[0])[0]:
        g,U,B,K=[J['bow'+i] for i in 'GUDK']
        bow=[g+(U-B)*.5*t+((U+B)*.5-g)*t*t for t in np.linspace(-1,1,17)]
    else:
        bow=[at(12-27*t,-9.2+4.5*(2*t-1)**2,-25+41*t) for t in np.linspace(0,1,17)]
        K=(bow[0]+bow[-1])/2
    m.line=.18;m.tube('wood',bow,[.46+.32*sin(pi*i/16) for i in range(17)],8,dark=lambda t,a:(.38,-.24,.21,-.13)[round(t*16)%4])
    m.line=.045
    for tip in [bow[0],bow[-1]]:m.tube('string',[tip,K],.17,5)
    if J.get('bowF',[0,0])[1]:
        T=J['arrT'];d=unit(T-K)
        m.tube('wood',[K,T],.29,6);m.tube('feather',[K+d,K+4*d],[.66,.28],6)
        m.tube('helm',[T-1.8*d,T],[.66,.06],5)
    if J.get("cup",[0])[0]:
        c=J["haR"];d=unit(Z+.55*(c-J["wrR"]));m.tube("case",[c-d*1.4,c+d*1.9],[1.34,1.74],8);m.tube("brass",[c+d*1.8,c+d*2.16],1.78,8)
    return m
build=figure
