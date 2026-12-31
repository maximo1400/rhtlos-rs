"""Friar Tuck in the original's costume, built round the fitted joints (the manner of robin/model.py). x right, y forward, z up; 1 = one original pixel."""
from math import cos,sin,pi,tau,radians
import numpy as np
A=lambda *v:np.array(v,float)
def unit(v): return v/max(np.linalg.norm(v),1e-9)
def lerp(a,b,t): return a+(b-a)*t
# Flat faces round a part. A face, not a corner, looks to the side and to the front.
FACES={"habit":10,"mantle":10,"hood":8,"sleeve":6,"hand":6,"sole":6,"leather":6}
def flat(n,a): return 1.03*(pi/n/sin(pi/n)*cos(pi/n))**.0*(1+.35/n)*cos(pi/n)**.6/cos((a+pi/n)%(tau/n)-pi/n)
class Mesh:
    def __init__(s): s.v=[];s.f=[];s.m=[];s.t=[];s.d=[];s.w=[];s.k=0;s.line=.34   # d: painted shade, 0..1; w: width of the dark outline; line: the width in use
    def loft(s,mat,rings,sides=20,closed=True,shape=None,dark=None,length=None,move=None,paint=None):
        n0=len(s.v);s.k+=1;far=0;o=s.k*17.3;F=FACES.get(mat)
        if F: sides=2*F*max(1,round(sides/(2*F)))
        for i,(p,x,y) in enumerate(rings):
            rr=max(np.linalg.norm(x),np.linalg.norm(y));far+=np.linalg.norm(p-rings[i-1][0]) if i else 0
            for j in range(sides):
                a=tau*j/sides;k=(shape(i,a) if shape else 1)*(flat(F,a) if F else 1)
                s.v.append(p+x*cos(a)*k+y*sin(a)*k+(move(i,a) if move else 0));s.t.append((o+rr*cos(a),rr*sin(a),far if length is None else length*i/(len(rings)-1)));s.d.append(dark(i/(len(rings)-1),a) if dark else 0.);s.w.append(s.line)
                if i: b=n0+i*sides;l,r=b+j,b+(j+1)%sides;s.f.append((l-sides,r-sides,r,l));s.m.append(paint(i,a+pi/sides) if paint else mat)
        if closed:
            for r0,rev in ((n0,1),(n0+(len(rings)-1)*sides,0)):
                c=len(s.v);s.v.append(np.mean(s.v[r0:r0+sides],0));s.t.append(tuple(np.mean(s.t[r0:r0+sides],0)));s.d.append(s.d[r0]);s.w.append(s.line)
                for j in range(sides):
                    q=(r0+j,r0+(j+1)%sides,c);s.f.append(q[::-1] if rev else q);s.m.append(mat)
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

def joints(z,job):
    return {str(k):v.astype(float) for k,v in zip(z['names'],z[job]) if np.isfinite(v).all()}

def axes(J):
    """Pelvis and chest frames (columns right, forward, up); standing poses without them stand straight."""
    P,S=J['pelvis'],J['chest'];U=A(0,0,1.)
    def fr(x,z): x=unit(x);z=unit(z-x*x.dot(z));return np.stack([x,np.cross(z,x),z],1)
    return fr(J['hiR']-J['hiL'],J['peu']-P if 'peu' in J else U),fr(J['shR']-J['shL'],J['chu']-S if 'chu' in J else U)
def body(J):
    """at(x,y,h): a place on the trunk, told in the measures of the standing figure (h above the ground, y forward). Low it goes with the hips, high with the shoulders."""
    Rp,Rc=axes(J);P,S=J['pelvis'],J['chest']
    def at(x,y,h):
        w=smooth(22,31,h);return (1-w)*(P+Rp@A(x,y,h-19.9))+w*(S+Rc@A(x,y+1.58,h-33.67))
    return at,Rp,Rc
BALLS=np.load(__file__.rsplit('/',1)[0]+'/robe.npz')['balls']
HEM=.7     # where on the shin the habit ends
def shin(J,s,Rp):
    """Where the cloth takes the shin to end: from a bent knee it hangs, it does not follow the leg back."""
    k,n=J['kn'+s],J['an'+s];b=unit(n-k);dn=-Rp[:,2];w=smooth(.25,.85,b.dot(dn));return k+unit(w*b+(1-w)*(dn+.35*b))*np.linalg.norm(n-k)*(.6+.4*w)
def skirt(J):
    """ring(i,a): the habit below the belt as a bag round both legs: at every height the hull of two ovals, one on either leg."""
    at,Rp,Rc=body(J);X,Y,Z=Rp.T;G={}
    for s in 'LR':
        h,k,n=J['hi'+s],J['kn'+s],shin(J,s,Rp);t,b=unit(k-h),unit(n-k);G[s]=(h,k,n,t,b,HEM-.3*smooth(17.5,13,J['pelvis'][2])*smooth(.35,1.,1-t.dot(-Rp[:,2])*.5-.5*max(-t[2],0)))
    spread=abs((G['L'][1]+G['L'][2]-G['R'][1]-G['R'][2]).dot(Y))/2+.6*abs((G['L'][1]+G['L'][2]-G['R'][1]-G['R'][2]).dot(Z))/2
    P0=J['pelvis'];N0=P0
    deep=8.3+3.*max(0,1-spread/13)
    # height standing, half width on a leg, share of the depth, forward
    T=[(20.5,6.5,.95,.7),(17,6.95,.99,.6),(13.5,7.3,1.,.25),(10.5,7.4,1.,.1),(7.6,7.2,.98,0),(5.6,6.75,.94,0),(4.4,6.3,.9,0)]
    R=[]
    for h,w,d,y in T:
        q=[]
        for s in 'LR':
            H,K,N_,t,b,hem=G[s]
            # round the knee in a bow
            u=(19.9-h)/8 if h>12 else 1+(12-h)/(12-4.5)*hem
            side=-1 if s=='L' else 1;f=lambda u:H+(K-H)*u if u<1 else K+(N_-K)*(u-1)
            p=(f(max(u-.3,-.1))+2*f(u)+f(u+.3))/4 if u<1.45 else f(u);v=unit(.55*unit(t+(b-t)*smooth(.5,1.5,u))-.45*Z)
            p=p+X*side*max(0,5.0-(p-(P0+(N0-P0)*0)).dot(X)*side)
            x=unit(X-v*v.dot(X));yy=np.cross(x,v);q.append((p+yy*y,x*w,yy*deep*d))
        R.append(q)
    def ring(i,a):
        (l,xl,yl),(r,xr,yr)=R[i];o=(xl+xr)/2*cos(a)+(yl+yr)/2*sin(a)
        w=1/(1+np.exp(-np.clip(.42*unit(o).dot(r-l),-30,30)));return l+(r-l)*w+(xl+(xr-xl)*w)*cos(a)+(yl+(yr-yl)*w)*sin(a)
    # The volumes the poses were found with: the cloth goes round the outside of them.
    B=[]
    for k,x,y,t,r in BALLS:
        if k==0: B.append((P0+Rp@A(x,y,t),r*1.05));continue
        s='L' if k<3 else 'R';q=int(k-1)%2;a,b=(J['hi'+s],J['kn'+s]) if q==0 else (J['kn'+s],shin(J,s,Rp));v=unit(b-a);xx=unit(X-v*v.dot(X));B.append((lerp(a,b,t)+xx*x+np.cross(xx,v)*y,r*1.05))
    BC=np.array([b[0] for b in B]);BR=np.array([b[1] for b in B])
    def full(c,p):
        d=p-c;n=np.linalg.norm(d);u=d/max(n,1e-6);q=BC-c;b=q@u;D=b*b-(q*q).sum(1)+BR**2;e=np.where(D>0,b+np.sqrt(np.maximum(D,0)),0);return e.max(),n,u
    return ring,len(T),full
def _build(J,mesh_type,portrait):
    J=dict(J);m=mesh_type();held='ma0' in J and J['hung'][0]<.5 if 'hung' in J else False
    if held: J['Rgrip']=J['ma1']-J['ma0']
    U=A(0,0,1);at,Rp,Rc=body(J);X,Y,Z=Rc.T;PX,PY,PZ=Rp.T
    m.ref=(-Z,X);O=A(0,0,0)
    def panel(a):return crease(4*a+.28)
    # The habit below the belt.
    ring,n,full=skirt(J);NS=60;F_=3;V=[[ring(i,tau*j/NS) for j in range(NS)] for i in range(n)]
    top=[[at(x*cos(tau*j/NS),y0+y*sin(tau*j/NS),h) for j in range(NS)] for h,x,y,y0 in [(26.1,10,9.2,.7),(24.3,11.1,10.4,.9)]];V=top+V
    V=[c for c in curve([np.array(v) for v in V],F_)]
    V+=[V[-1]*.72+V[-1].mean(0)*.28+unit(V[-4].mean(0)-V[-1].mean(0))*1.2];L_=len(V)-1
    def onlegs(i,a): return smooth(3,9,i)
    m.loft('robe',[(v.mean(0),O,O) for v in V],NS,move=lambda i,a:0,shape=lambda i,a:0,dark=lambda t,a:0) if 0 else None
    M_=np.zeros((L_,NS));N_=np.zeros((L_,NS));DU=np.zeros((L_,NS,3));CC=[]
    for i in range(L_):
        c=V[i].mean(0);CC.append(c)
        for j in range(NS): M_[i,j],N_[i,j],DU[i,j]=full(c,V[i][j])
    for _ in range(3): M_=(np.roll(M_,1,1)+2*M_+np.roll(M_,-1,1))/4
    for _ in range(2): M_[1:-1]=(M_[:-2]+2*M_[1:-1]+M_[2:])/4
    for i in range(L_):
        g=smooth(1,5,i)*(1-.25*smooth(L_-4,L_-1,i));e=N_[i]+(np.maximum(M_[i],N_[i]*.8)-N_[i])*g;V[i]=CC[i]+DU[i]*e[:,None]
    V[-1]=V[-2]*.72+V[-2].mean(0)*.28+unit(V[-5].mean(0)-V[-2].mean(0))*1.2
    if hasattr(m, "drape"):
        m.drape(V, PZ)
    # The front of the cloth is stiff and carries the club: it never sinks behind it.
    if not hasattr(m, 'weapon') and J.get('hung',A(0,0,0))[0]>.5 and 'ma0' in J:
        b,t=J['ma0'],J['ma1'];d=unit(b-t);out=unit(PY-d*d.dot(PY));sd=np.cross(out,d);l_=np.linalg.norm(b-t)
        for i,v in enumerate(V[:-1]):
            if i<3: continue
            for j in range(NS):
                a=tau*j/NS
                if sin(a)<=.2: continue
                r=v[j]-t;x_=r.dot(sd);z_=r.dot(d);z_=min(z_,l_+1);lack=r.dot(out)+.95
                g=smooth(9.5,1.5,abs(x_)) if 0 else 1-smooth(1.5,9.5,abs(x_))
                if z_>0: V[i][j]=v[j]-out*lack*g*(1 if lack<0 else .3)*smooth(3,7,i)
        V[-1]=V[-2]*.72+V[-2].mean(0)*.28+unit(V[-5].mean(0)-V[-2].mean(0))*1.2
        # and the club lies on it.
        o0=o1=0
        for i,v in enumerate(V[:-1]):
            for j in range(NS):
                r=v[j]-t;z_=r.dot(d)
                if abs(r.dot(sd))<1.6 and 3<z_<l_ and sin(tau*j/NS)>.3:
                    q=r.dot(out)+.35
                    if z_>l_*.45: o1=max(o1,q)
                    else: o0=max(o0,q)
        J['ma0'],J['ma1']=b+out*o1,t+out*min(o0,2)
    n0=len(m.v);m.k+=1
    for i,v in enumerate(V):
        c=v.mean(0)
        for j in range(NS):
            a=tau*j/NS;g=smooth(4,L_-2,i);f=abs(sin(a))**14;k=1-.07*g*f*(sin(a)>0)-.07*g*f*(sin(a)<0)-.012*panel(a)*g
            p=c+(v[j]-c)*k+(PZ*.5*f*smooth(L_-5,L_-1,i) if i<L_ else 0);m.v.append(p)
            m.t.append((60+11*cos(a),11*sin(a),i*1.05));m.w.append(m.line)
            m.d.append(.4*f*g*(.7+.3*sin(a))+.12*panel(a)*g+.42*smooth(L_*.45,L_-1,i) if i<L_ else .3)
            if i:
                b=n0+i*NS;l,r=b+j,b+(j+1)%NS;m.f.append((l-NS,r-NS,r,l));am=a+pi/NS;front=sin(am)>.9+.07*sin(i*1.9+2*am)
                m.m.append('lining' if i==L_ else 'panel' if front and i>4 else 'robe')
    for r0,rev,q in ((n0,1,'robe'),(n0+L_*NS,0,'lining')):
        c=len(m.v);m.v.append(np.mean(m.v[r0:r0+NS],0));m.t.append(m.t[r0]);m.d.append(.3);m.w.append(m.line)
        for j in range(NS): t=(r0+j,r0+(j+1)%NS,c);m.f.append(t[::-1] if rev else t);m.m.append(q)
    # Ends of the cord on his left.
    m.line=.1
    for da,n_ in ((-.10,13),(.0,15),(.09,14)):
        ja=(pi-.12+da)/tau*NS;q=[]
        for i in range(1,min(n_,L_)): j=int(ja);v=V[i][j]*(1-ja+j)+V[i][j+1]*(ja-j);c=V[i].mean(0);q.append(v+unit(v-c)*(.55+.25*sin(i*.9+da*40)))
        if n_==15: q=[q[0]-PZ*0]+q
        m.tube('rope',q,.42,6)
    m.oval('rope',V[1][int((pi-.12)/tau*NS)]-PX*.6,(PX,PY,PZ),(.7,1.1,.9),8,4)
    # The upper habit, and over it the cape of the hood.
    tr=lambda *r:(at(0,r[3],r[0]),(at(r[1],r[3],r[0])-at(-r[1],r[3],r[0]))/2,(at(0,r[3]+r[2],r[0])-at(0,r[3]-r[2],r[0]))/2)
    m.loft('habit',straight([tr(*r) for r in [(25.4,9.9,9.2,.7),(27,10.2,9.6,.6),(29.6,9.9,9.3,.3),(32,9.,8.4,-.1),(35,7,6.6,-.8),(37.2,3.9,4.2,-1.5)]],3),60,
           shape=lambda i,a:1-.02*crease(3*a+i*.22),dark=lambda t,a:.1*crease(3*a+t*3)+.3*(1-t)**4)
    m.loft('mantle',straight([tr(*r) for r in [(30.2,8.4,8.,-.2),(30.7,9.3,8.9,0),(32,8.9,8.6,-.3),(33.7,7.9,7.75,-.7),(35.9,5.9,6.,-1.2),(37.6,3.7,4.1,-1.7)]],3),60,
           move=lambda i,a:-Z*(1.5*max(0,-sin(a))+1.*max(0,sin(a))**3-.9*abs(cos(a))**2)*max(0,1-i/9),shape=lambda i,a:1-.03*crease(2.5*a+.6)*max(0,1-i/15),dark=lambda t,a:.3*(1-min(1,t*5))+.1*crease(2.5*a+.6))
    # Hood, thrown back, its rim standing behind the head.
    m.loft('hood',[tr(*r) for r in [(30.6,2.2,2,-7.3),(33,5.8,2.9,-6.3),(35.6,6.,3.3,-5.2),(37.,5.3,2.8,-5.5),(38.,4.2,2.1,-6.),(38.7,2.7,1.4,-6.3),(39.,1.2,.7,-6.4)]],32,
           move=lambda i,a:Z*abs(cos(a))*max(0,2-i)*.5,dark=lambda t,a:.3*crease(3*a+1))
    m.line=.2
    for q in (-1,1):
        m.tube('hood',[at(q*x,y,h) for x,y,h in [(0,-7.4,37.),(4,-5.9,37.2),(5.4,-1.8,36.2),(4.5,2.,34.9),(0,5.8,33.2)]],[1,1.1,1.2,.95,.65],8)
    m.tube('dark',[at(3.7*cos(a),-1.4+4.2*sin(a),36.7-.5*sin(a)) for a in np.linspace(0,tau,25)],.8,6)
    # Cincture and cross.
    m.line=.11
    def rope(a):return at(10.65*cos(a),.75+9.85*sin(a),26.5-.4*sin(a)**2+1.3*max(0,sin(a))**2)
    m.tube('rope',[rope(a) for a in np.linspace(0,tau,41)],.68,8,up=PZ,shape=lambda i,a:1+.085*sin(a*3+i*2))
    m.tube('cross',[at(0,8.9,32.6),at(0,9.7,30.7),at(0,10.6,27.9)],.7,6)
    m.tube('cross',[at(x,9.85-.06*x*x,31.1) for x in [-2.05,0,2.05]],.6,6)
    if hasattr(m, 'weapon'):
        m.weapon(J)
    else:
        if 'ma0' in J: mace(m,J['ma0'],J['ma1'],J.get('hung',A(0,0,0))[0]>.5)
        if J.get('hung',A(1,1,1))[0]>.5:
            t=J['ma1'] if 'ma1' in J else at(1,13,23);d=unit(t-J['ma0']) if 'ma0' in J else Z;m.tube('leather',[at(1,10.2,26.5),lerp(at(1,10.6,26.3),t-d*3.6,.5)+PY*.5,t-d*3.7],.55,6);m.oval('leather',t-d*4.6-PY*.5,(PX,PY,PZ),(1.4,1.2,1.3),10,5)
        else: m.oval('dark',at(.3,11.2,20.6),(PX,PY,PZ),(1.5,1.,1.3),10,5)   # the loop it hangs in
    for s,q in [('L',-1),('R',1)]:
        a,t=J['an'+s],J['to'+s];f=unit(t-a);sh_=unit(J['kn'+s]-a);x=unit(np.cross(f,sh_));u=np.cross(x,f)
        m.line=.23
        for mat,h,w in [('sole',.47,2.55),('toe',1.4,2.48)]:
            m.loft(mat,[(a+f*y+u*(h-1.95),-x*(w*r),u*(.38 if mat=='sole' else r*.82)) for y,r in [(-3.2,.55),(-2.4,.92),(2,.95),(6.,1),(7.6,.78),(8.1,.4)]],12)
        for y in [1.6,6.]:
            m.tube('leather',[a+f*y+x*i+u*h for i,h in [(-2.4,-.55),(-2.1,.5),(0,1),(2.1,.5),(2.4,-.55)]],.45,8)
        m.tube('skin',[a+sh_*.2,lerp(a,J['kn'+s],.3),lerp(a,J['kn'+s],.75)],[1.7,1.9,2.5])
        sleeve(m,J,s,q,X,Y,Z)
    portrait(m,J)
    return m
def fist(m,h,w,J):
    """The hand closed round the club."""
    u=unit(J['Rgrip']);d=h-w;d=unit(d-u*d.dot(u));x=np.cross(u,d);c=w+(h-w)*.86;m.line=.11
    m.tube('hand',[w-unit(h-w)*1.4,w,lerp(w,c,.7)],[1.3,1.25,1.2])
    m.oval('hand',c,(x,d,u),(1.45,1.5,1.75),12,6)
    for i in range(3): m.tube('hand',[c+u*(1.1-i*1.05)+d*1.1-x*1.1,c+u*(1.1-i*1.05)+d*1.65,c+u*(1.1-i*1.05)+d*1.1+x*1.2],[.5,.55,.5],7)
MACE=19.5
def mace(m,b,t,hung=False):
    """His club: a pale handle, a silver head; b its lower end, t its top."""
    d=unit(t-b);x=unit(np.cross(d,A(.3,1,.2)));y=np.cross(d,x);m.line=.14
    m.tube('wood',[b,lerp(b,t,.5),t-d*3],[.62,.6,.55],8)
    if hung: m.tube('leather',[t-d*3.6,t-d*5,t-d*8.4],[1.25,1.15,.95],8)
    m.loft('metal',[(t+d*h,x*w,y*w) for h,w in [(-3.8,.75),(-3.3,.95),(-2.7,1.4),(-1.5,1.6),(-.6,1.2),(-.1,.55)]],10)
def sleeve(m,J,s,q,X,Y,Z):
    U=A(0,0,1.);sh,e,w,h=[J[k+s] for k in ['sh','el','wr','ha']];m.line=.3;f=unit(w-e);u_=unit(e-sh)
    pts=[sh-X*2.6*q-Z*.5,sh-X*q*.5-Z*.9,lerp(sh,e,.5)-U*1.1,lerp(sh,e,.88)-f*.2-U*.9,lerp(e,w,.2)-f*.1-U*.7,lerp(e,w,.55)-U*.5,w-f*.2-U*.3,w+f*.7-U*.2];rad=[2.2,2.55,2.8,3.05,3.3,3.55,3.9,4.05]
    down=-U-f*(-U).dot(f);n=len(m.v)
    m.tube('sleeve',pts,rad,24,shape=lambda i,a:1-.05*crease(3*a+.3*i),dark=lambda t,a:.12*crease(3*a+1.5*t)+.12*smooth(.8,1,t))
    # The wide mouth hangs: what lies below the arm sinks.
    for i in range(len(pts)):
        g=[0,0,0,0,.15,.5,.95,1.][i]
        for j in range(24):
            k=n+i*24+j;r=m.v[k]-pts[i];z=max(0,unit(r).dot(down));m.v[k]=m.v[k]+down*1.9*g*z*z-f*.9*g*z*0
    c=len(m.v)-1;m.v[c]=np.mean(m.v[n+7*24:n+8*24],0)-f*.9
    for k in range(len(m.f)-24,len(m.f)): m.m[k]='cuff'
    m.line=.11;d=unit(h-w);side=unit(X*q-d*d.dot(X*q));fw=unit(np.cross(side,d))*q
    if s+'grip' in J: fist(m,h,w,J);return
    # A plump hand: palm, one mitten of fingers, a thumb.
    m.tube('hand',[w-d*1.6,w,w+d*1.4],[1.4,1.4,1.3])
    m.loft('hand',[(w+d*y+side*z,fw*a*1.15,side*b*1.15) for y,a,b,z in [(.9,1.1,.95,0),(2,1.55,1.05,.05),(3.3,1.5,.95,0),(4.4,1.2,.75,-.25),(5.,.6,.45,-.4)]],12)
    m.tube('hand',[w+d*1.7+fw*1.,w+d*2.6+fw*1.75,w+d*3.5+fw*1.95-side*.2],[.72,.68,.5],8)

def face(m,J):
    o=J['head'];f=unit(J['hdf']-o);u=unit(J['hdu']-o);x=unit(np.cross(f,u))
    f0,u0=f*cos(.1)+u*sin(.1),u*cos(.1)-f*sin(.1)      # the crown sits level; the face looks up a little
    f,u=f*cos(.35)+u*sin(.35),u*cos(.35)-f*sin(.35)
    p=lambda a,b,c:o+x*a+f*b+u*c
    ax=(x,f,u);m.line=.18;m.ref=(u,x)
    m.loft('skin',[(p(0,b,h),x*w,f*d) for h,b,w,d in [(-4.7,.9,2.2,2.2),(-3.7,.7,3.6,3.2),(-2.3,.3,4.2,3.8),(-.9,.1,3.95,3.8),(.8,0,3.4,3.6),(2.1,-.2,2.8,3.1),(3.05,-.25,1.85,2.),(3.3,-.26,.65,.75)]],14)
    m.line=.11
    # A monk's cut: a thin ragged brown ring round the crown, a bald patch inside it, shaven below it at the back and sides.
    c=lambda a,b,h:o+x*a+f0*b+u0*h
    m.loft('hair',[(c(0,-.1,h),x*w,f0*d) for h,w,d in [(2.5,2.85,3.1),(2.85,2.8,3.05),(3.5,2.65,2.9),(4.15,2.15,2.35),(4.25,1.75,1.9),(3.6,1.5,1.65)]],28,move=lambda i,a:u0*.35*sin(7*a)*(i==0),shape=lambda i,a:1+.06*cos(9*a)*(1-i/4))
    m.oval('skin',c(0,-.05,3.4),(x,f0,u0),(1.75,1.9,.5),12,5)
    m.tube('hair',[c(-1.9,2.6,2.6),c(-.6,3.2,2.55),c(.7,3.2,2.7),c(1.9,2.6,2.6)],[.25,.45,.4,.25],6)
    m.oval('skin',p(0,3.67,-.72),ax,(.86,.82,.84),9,5)
    m.oval('skin',p(0,3,-2.78),ax,(1.53,.61,.84),10,4)
    for q in (-1,1):
        m.oval('skin',p(q*3.6,.0,.1),ax,(.55,.73,1.02),9,5)
        m.oval('white',p(q*1.31,3.27,.02),ax,(.6,.26,.25),8,4)
        m.oval('eye',p(q*1.31,3.5,.04),ax,(.25,.14,.24),8,4)
        m.tube('hair',[p(q*.65,3.61,.57),p(q*1.42,3.34,.83),p(q*2.15,2.74,.58)],[.18,.26,.14],7)
        m.tube('lip',[p(0,3.72,-1.93),p(q*.7,3.62,-1.9),p(q*1.4,3.35,-1.66)],[.14,.16,.08],6)

# ---- What only some pictures have
def sheet(m,mat,P,dark=None,hem=0,line=None):
    """A sheet of cloth through the grid P (rows, columns, 3), a little thick so that both sides show."""
    n0=len(m.v);r,c=len(P),len(P[0]);m.k+=1;o=m.line;m.line=line or o
    for i in range(r):
        for j in range(c): m.v.append(P[i][j]);m.t.append((m.k*17.3+j*.7,j*.35,i*1.1));m.d.append(dark(i/(r-1),j/(c-1)) if dark else 0.);m.w.append(m.line)
    for i in range(1,r):
        for j in range(1,c): b=n0+i*c+j;m.f.append((b-c-1,b-c,b,b-1));m.m.append('cloakhem' if i<=hem else mat)
    m.line=o
def cloak(m,J,st):
    """The coarse brown cloak he hides under: 1 closed over him, 2 open before, 3 slipping down behind, 4 a heap at his heels."""
    at,Rp,Rc=body(J);m.line=.3
    if st in(1,2):
        T=[(.2,16.2,15.,0),(1.6,15.4,14.3,0),(3.,14.7,13.6,0),(8,14.1,13.,0),(16,14.2,13.2,.2),(23,14.3,13.2,.3),(28,14.,12.4,.1),(32,12.6,10.8,-.5),(35.5,9.6,8.6,-1.3),(38,6.6,6.8,-2),(40.5,5.5,6.2,-2.2),(42.7,4.6,5.1,-2.6),(44.2,2.9,3.2,-2.8),(44.9,.6,.7,-2.8)]
        R=np.array(T);n=27;H=np.linspace(0,len(T)-1,40);R=np.stack([np.interp(H,range(len(T)),R[:,k]) for k in range(4)],1);P=[];gap=.03 if st==1 else 1.05
        for i,(h,w,d,y) in enumerate(R):
            g=gap if st==1 else gap*(1-.45*smooth(33,37,h)*(1-smooth(41,44,h)))*(1-smooth(41.5,44,h))
            if st==1 and 37.2<h<41.4: g=.62
            row=[]
            for j in range(n*2+1):
                a=pi/2+g+(tau-2*g)*j/(2*n);fold=1-.045*crease(4.5*a+.4)*(1-smooth(5,34,h))+.012*sin(11*a+h)
                row.append(A(w*cos(a)*fold,y+d*sin(a)*fold,max(h+(.9*sin(5*a) if h<1 else 0),.1)))
            P.append(row)
        sheet(m,'cloak',P,lambda t,s_:.14*crease(t*21+.6*sin(9*s_)+s_*2)+.12*crease(13*s_)-.05,hem=3)
    if st==3:
        P=[]
        for i,(h,w,d,y) in enumerate([(.2,15.5,13.5,-1),(1.8,14.6,12.8,-1),(3.2,13.8,12.2,-1),(9,13.2,12.4,-1.3),(16,13.4,13.6,-2),(22,13.6,14.6,-2.6),(26,12.4,14.4,-2.8),(29,9.8,12.6,-2.6),(30.5,7.,10.2,-2.2),(29.5,6.,8.6,-1.6)]):
            P.append([A(w*cos(a)*(1-.04*crease(4*a)),y+d*sin(a),h) for a in np.linspace(pi*.97,tau+pi*.03,41)])
        P=[c for c in curve([np.array(r) for r in P],3)];sheet(m,'cloak',P,lambda t,s_:.14*crease(t*14+.6*sin(9*s_))+.1*crease(13*s_)-.05,hem=5)
    if st==4:
        for y,h,w,d,mat in ((-11.5,9.,8.6,5.,'cloak'),(-15.5,5.,9.2,6.,'cloak'),(-20,2.4,9.,4.6,'cloakhem')):
            m.loft(mat,[(A(0,y,h*k),A(w*r,0,0),A(0,d*r,0)) for k,r in ((0,1),(.45,1.03),(.8,.93),(1.15,.7),(1.4,.35),(1.45,.05))],36,shape=lambda i,a:1+.05*sin(5*a+i)-.05*crease(3*a),dark=lambda t,a:.25*crease(3*a+t*4))
def arrow(m,a,b):
    """An arrow in him: a in the body, b the feathered end."""
    d=unit(b-a);L=np.linalg.norm(b-a);x=unit(np.cross(d,A(.2,.1,1)));y=np.cross(d,x);m.line=.12;n=max(2,int(L/2.2))
    for i in range(n): m.tube('shaft' if i%2 else 'wood',[a+d*L*i/n,a+d*L*(i+1)/n],.42,6)
    for k in range(3):
        w=x*cos(k*tau/3)+y*sin(k*tau/3);m.tube('metal',[b-d*3,b-d*2.4+w*.6,b-d*.4+w*.6,b],[(.12,.3),(.12,.7),(.12,.6),(.1,.2)],6,up=np.cross(w,d))
def bone(m,a,b,meat):
    d=unit(b-a);x=unit(np.cross(d,A(.2,.1,1)));y=np.cross(d,x);m.line=.13;ax=(x,y,d)
    m.tube('cross',[a,lerp(a,b,.5),b],[.6,.5,.6],8)
    for p,q in ((a,-1),(b,1)):
        for s in (-1,1): m.oval('cross',p+x*s*.6+d*q*.2,ax,(.75,.65,.75),8,5)
    if meat>0: m.oval('meat',lerp(a,b,.5),ax,(2.*meat,1.8*meat,np.linalg.norm(b-a)*.36),12,8)
def cord(m,a,b,out,n=16):
    """The cord he ties with, slack between his hands."""
    m.line=.1;c=lerp(a,b,.5)+out;m.tube('rope',curve([a,lerp(lerp(a,c,.55),a+out*.7,.35),c,lerp(lerp(b,c,.55),b+out*.7,.35),b],n//4),.34,6)
def build(J,mesh_type=Mesh,portrait=face):
    if 'clk' in J and J['clk'][0]<1.5:
        m=Mesh();m.ref=(A(0,0,-1),A(1,0,0));face(m,J);cloak(m,J,1);return m
    m=_build(J,mesh_type,portrait)
    if min(J['anL'][2],J['anR'][2],J['toL'][2],J['toR'][2])>-2.5:
      for f,n in zip(m.f,m.m):   # cloth lies on the ground, it does not go through it
        if n in('robe','panel','habit','lining'):
            for i in f:
                if m.v[i][2]<.35: m.v[i]=A(m.v[i][0],m.v[i][1],.35)
    if 'clk' in J: cloak(m,J,int(J['clk'][0]+.5))
    if 'arA' in J: arrow(m,J['arA'],J['arB'])
    if 'boA' in J: bone(m,J['boA'],J['boB'],J['boM'][0])
    if 'roO' in J: cord(m,J['haL'],J['haR'],J['roO'])
    return m
figure=build
