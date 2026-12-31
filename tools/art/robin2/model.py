"""Robin in the original's costume, built round the fitted joints. x right, y forward, z up; 1 = one original pixel."""
from math import cos,sin,pi,tau,radians
import numpy as np
A=lambda *v:np.array(v,float)
def unit(v): return v/max(np.linalg.norm(v),1e-9)
def lerp(a,b,t): return a+(b-a)*t
# Flat faces round a part. A face, not a corner, looks to the side and to the front.
FACES={'hose':6,'boot':6,'shaft':6,'quiver':6,'cuff':6,'skirt':8,'trim':8,'tunic':8,'mantle':6,'belt':8,'bracer':6,'strap':6,'leather':6,'hat':6,'band':6,'hand':4,'sole':4}
def flat(n,a): return 1.03*(pi/n/sin(pi/n)*cos(pi/n))**.0*(1+.35/n)*cos(pi/n)**.6/cos((a+pi/n)%(tau/n)-pi/n)
class Mesh:
    density = 1
    def __init__(s): s.v=[];s.f=[];s.m=[];s.t=[];s.d=[];s.w=[];s.k=0;s.line=.45   # d: painted shade, 0..1; w: width of the dark outline; line: the width in use
    def loft(s,mat,rings,sides=20,closed=True,shape=None,dark=None,length=None):
        n0=len(s.v);s.k+=1;far=0;o=s.k*17.3;F=FACES.get(mat)
        if F: sides=2*F*max(1,round(sides/(2*F)))
        sides *= s.density
        for i,(p,x,y) in enumerate(rings):
            rr=max(np.linalg.norm(x),np.linalg.norm(y));far+=np.linalg.norm(p-rings[i-1][0]) if i else 0
            for j in range(sides):
                a=tau*j/sides;k=(shape(i,a) if shape else 1)*(flat(F,a) if F else 1)
                s.v.append(p+x*cos(a)*k+y*sin(a)*k);s.t.append((o+rr*cos(a),rr*sin(a),far if length is None else length*i/(len(rings)-1)));s.d.append(dark(i/(len(rings)-1),a) if dark else 0.);s.w.append(s.line)
                if i: b=n0+i*sides;l,r=b+j,b+(j+1)%sides;s.f.append((l-sides,r-sides,r,l));s.m.append(mat)
        if closed:
            for r0,rev in ((n0,1),(n0+(len(rings)-1)*sides,0)):
                c=len(s.v);s.v.append(np.mean(s.v[r0:r0+sides],0));s.t.append(tuple(np.mean(s.t[r0:r0+sides],0)));s.d.append(s.d[r0]);s.w.append(s.line)
                for j in range(sides):
                    q=(r0+j,r0+(j+1)%sides,c);s.f.append(q[::-1] if rev else q);s.m.append(mat)
        return sides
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
def patch(t,a,n=0):
    "bright and dark patches on cloth, 0..1, hanging on the body"
    v=sin(3*a+1.3+n)*sin(2*a-5*t+.7*n)+.7*sin(5*a+4*t+2*n+.5)*sin(3.3*t*2+a+n);return min(max(.5+1.3*v,0),1)
def body(J, face=None, density=1):
    m=Mesh();m.density=density;up=A(0,0,1)
    # Up is the world's while he is more or less upright (all the walking and standing), and the body's own when he lies, rolls or crouches low.
    hc=(J['hiL']+J['hiR'])/2;bz=unit((J['shL']+J['shR'])/2-hc);lie=0. if 'bowF' in J and 'hdf' not in J else 1-smooth(cos(radians(65)),cos(radians(28)),bz[2]);UP=up   # the crouches of poses_bow go by st, below
    thm=(unit(J['knL']-J['hiL'])+unit(J['knR']-J['hiR']))/2;curl=lie*(1-smooth(.1,.75,-thm.dot(bz)));down=unit(lerp(-up,unit(-bz+.55*(1-curl)*thm),lie));up=unit(lerp(up,bz,lie))   # down: the way the skirt falls
    px=unit(J['hiR']-J['hiL']);cx=unit(J['shR']-J['shL']);hips=(J['hiL']+J['hiR'])/2
    # Crouched on his feet (st: 0 upright, 1 crouched; only poses with the joint bowF): the trunk's own axis takes the place of the vertical
    st=smooth(.9,.62,bz[2]) if 'bowF' in J and 'hdf' not in J else 0;tup=unit(lerp(up,bz,st)) if st else up
    pel=lerp(J['pelvis'],hips+tup*1.5,.6);neck=(J['shL']+J['shR'])/2+tup*4.6+unit(np.cross(up,cx))*.6;sp=unit(neck-pel);H=np.linalg.norm(neck-pel)
    if st: down=-unit(lerp(up,sp,.55*st))   # how the skirt hangs
    def ring(t,w,d,off=0,tw=None):
        x=unit(lerp(px,cx,np.clip(t if tw is None else tw,0,1)));y=unit(np.cross(sp if t>0 else -down,x));x=np.cross(y,sp if t>0 else -down)
        return (pel+(sp if t>0 else -down)*H*t+y*off,x*w,y*d)
    m.ref=(-sp,unit(px-sp*px.dot(sp)))
    # Legs
    for s in 'LR':
        h,k,a,t=J['hi'+s],J['kn'+s],J['an'+s].copy(),J['to'+s].copy()
        # a foot's own up is the shin's when he does not stand on it
        w=max(lie,smooth(.75,.95,abs(unit(t-a)[2])) if 'hdf' in J else 0);fu=unit(lerp(UP,unit(k-a),w));a=a+fu*1.6;v=t-a;foot=unit(v-UP*v[2]*.4*(1-w)-fu*v.dot(fu)*.4*w)
        Q_=[h+up*1.5,lerp(h,k,.45),k,lerp(k,a,.4),lerp(k,a,.88)];q=[lerp(u,v,i/5) for u,v in zip(Q_,Q_[1:]) for i in range(5)]+[Q_[-1]]
        r=np.interp(np.linspace(0,1,len(q)),[0,.25,.5,.62,.8,1],[2.95,2.5,1.95,2.05,1.55,1.4])
        m.tube('hose',q,[(x,x*1.03) for x in r],20,shape=lambda i,a:1.02-.08*crease(i*.62+.5*sin(a+1))*(.4+.6*smooth(.35,.5,i/20)),dark=lambda t,a,q=(1 if s=='L' else -1):.7*smooth(.34,.72,t)+.62*smooth(.25,.85,q*cos(a))*(.6+.4*patch(3*t,a,q))+.3*crease(t*12.4+.5*sin(a+1)))
        c=lerp(k,a,.64);low=a+fu*.3
        m.tube('shaft',[c,lerp(c,low,.35),lerp(c,low,.75),low,a-fu*.9],[2.0,1.95,1.78,1.82,1.92],16,shape=lambda i,a:1.02-.07*crease(i*1.1+a),dark=lambda t,a:.25*crease(t*7+a))
        m.tube('cuff',[lerp(c,low,-.05),lerp(c,low,.03),lerp(c,low,.2),lerp(c,low,.26)],[2.1,2.3,2.3,2.05],16)
        fz=unit(np.cross(np.cross(foot,fu),foot));side=np.cross(foot,fz)
        heel=a-foot*1.9-fz*1.5
        L=[(-.2,.9,.8,.3),(.5,1.75,1.7,.5),(2.3,1.85,1.75,.6),(4.6,1.95,1.35,.2),(6.8,1.75,.95,-.1),(8.2,1.25,.65,-.2),(8.45,1.,.45,-.25)]
        m.loft('boot',[(heel+foot*y+fz*(z+.55),side*w,fz*hh) for y,w,hh,z in L],14)
        m.loft('sole',[(heel+foot*y+fz*(-.75),side*(w+.12),fz*.42) for y,w,hh,z in L],14)
    # Skirt of the tunic: wide enough for the thighs.
    th=[lerp(J['hi'+s],J['kn'+s],.42) for s in 'LR'];hy=np.cross(-down,px)
    fr=max([(p-pel).dot(hy) for p in th]+[1.5])+3.9;bk=max([-(p-pel).dot(hy) for p in th]+[1.5])+3.3
    fold=lambda i,a:1.02-(.012+.010*i)*(crease(4.5*a+.3)+.7*crease(3.5*a+1.9))
    S=[(4.9,3.5,.30),(5.6,4.1,.13),(6.25,4.8,-.04),(6.9,5.3,-.205)]
    # Curled up, the thighs leave the skirt and it lies round over his seat.
    S=[tuple(lerp(a,b,curl) for a,b in zip(p,q)) for p,q in zip(S,[(4.9,3.6,.30),(6.5,5.3,.12),(6.6,5.8,-.12),(4.2,3.9,-.31)])]
    R=[]
    for i,(w,d,t) in enumerate(S):
        u=i/3*(1-curl)**.5;dd=lerp(d,(fr+bk)/2,u*u);R.append(ring(t,w,dd,(fr-bk)/2*u*u,0 if t<.2 else None))
    if st:   # crouched, it no longer flares: it is drawn round the seat and lies along each thigh
        q=[ring(t,w,d,o,0 if t<.2 else None) for t,w,d,o in ((.30,4.9,3.6,0),(.13,5.3,4.3,-.3),(-.06,5.3,4.6,-.4),(-.22,4.6,4.,0))];R=[tuple(lerp(u,v,st) for u,v in zip(r,k)) for r,k in zip(R,q)]
        for s in 'LR':
            h,k=J['hi'+s],J['kn'+s];d=unit(k-h);c=smooth(.35,-.75,d[2])   # c: how upright the thigh is; there it reaches lower
            h=h-px*(1 if s=='R' else -1)*.7;e=.42+.24*c;w=lerp(3.3,4.1,st)
            T=straight([(h-d*1.6+-down*.6,1.0),(h+d*.6+-down*.4,1.),(lerp(h,k,e*.7),.97),(lerp(h,k,e),.98)],4);sf=lambda i,a:1.02-.03*crease(3.5*a+.8)-.03*crease(i*.4+a)
            m.tube('skirt',[t[0] for t in T],[w*t[1] for t in T],32,shape=sf,dark=lambda t,a:.3*crease(3.5*a+.8)+.1)
            m.tube('trim',[lerp(h,k,e)-d*.1,lerp(h,k,e)+d*.35,lerp(h,k,e)+d*.5],[w*.985,w*.995,w*.95],32,shape=lambda i,a:sf(12,a))
    hy0=hy;p,x,y=R[-1];R=straight(R,3);m.loft('skirt',R,56,shape=lambda i,a:fold(i/3,a),dark=lambda t,a:.65*(1-smooth(.02,.34,t))+.8*patch(t,a)+.35*smooth(.05,.5,t)*crease(6.5*a+.3)+.15*t*crease(3.5*a+1.9))
    if curl<.5 and st<.5: m.loft('trim',[(p-down*.1,x*1.0,y*1.0),(p+down*.3,x*1.015,y*1.015),(p+down*.45,x*.97,y*.97)],56,shape=lambda i,a:fold(3,a),closed=lie<=0)
    # Over a lifted thigh the skirt lies on it instead of hanging down.
    if 'hdf' in J:
        for s in 'LR':
            h,k=J['hi'+s],J['kn'+s];t=unit(k-h);g=1-smooth(.35,.80,t.dot(down))
            if g>.02:
                e=.12+.42*g;fo=lambda i,a:1.02-.05*(crease(2.5*a+i*.2)+.7*crease(1.5*a+1.9))
                m.tube('skirt',[h-t*1.5,h+t*1.,lerp(h,k,e*.6),lerp(h,k,e)],[(3.1,3.3),(3.55,3.8),(3.6,3.85),(3.65,3.9)],24,shape=fo,dark=lambda t_,a:.25*crease(2.5*a+.3))
                m.tube('trim',[lerp(h,k,e-.01),lerp(h,k,e+.03)],[(3.7,3.95),(3.7,3.95)],24,shape=lambda i,a:fo(3,a))
    # Tunic
    body=straight([ring(.25,4.25,3.3,.2),ring(.42,4.85,3.45,.4),ring(.6,6.4,3.8,.4),ring(.78,7.4,3.8,.2),ring(.92,5.,3.4),ring(1.,3.1,2.9)],4)
    tf=lambda i,a:crease(2*a+i*.33)+.8*crease(3*a-i*.42+1)+.5*crease(i*.55+.8*sin(a))
    # Crouched, the light green of the skirt shows up the back as far as the mantle
    nb=round(11*st)
    if nb: m.loft('skirt',body[:nb+1],44,shape=lambda i,a:1.03-.05*tf(i,a),dark=lambda t,a:.35*tf(t*nb,a)+.05)
    m.loft('tunic',body[nb:],44,shape=lambda i,a:1.03-.05*tf(i+nb,a),dark=lambda t,a:.35*tf(nb+t*(20-nb),a)+(.45+.5*patch(2*t,a,1))*smooth(.08,.3,t))
    m.loft('belt',[ring(.25,4.6,3.7,.2),ring(.28,4.75,3.85,.2),ring(.315,4.6,3.7,.2)],28)
    b=ring(.29,1,1);front=b[0]+b[2]*4.05;ax=(b[1],b[2],sp)
    m.oval('brass',front,ax,(1.15,.35,1.05),8,4);m.oval('belt',front+b[2]*.2,ax,(.6,.35,.5),8,4)
    m.oval('leather',b[0]-b[1]*4.1-b[2]*2.2-sp*1.4,ax,(1.6,1.4,1.9));m.oval('strap',b[0]-b[1]*4.2-b[2]*2.3-sp*.4,ax,(1.7,1.5,.8))
    # The mantle with its cut hem
    mf=lambda i,a:crease(3.5*a+i*.12)+.8*crease(2.5*a-i*.2+1.1)+.6*crease(i*.42+.9*sin(2*a+.5))
    hem=lambda i,a:1.03-.042*mf(i,a)*(1-i/26)+(.13*(abs(sin(6.5*a))-.5)*(1-i/4) if i<4 else 0)
    m.loft('mantle',straight([ring(.60,8.5,3.6,.2),ring(.70,9.2,3.9,.2),ring(.835,9.3,3.7,.1),ring(1.0,4.3,3.2,.3),ring(1.03,3.1,3.,.5)],4),60,shape=hem,dark=lambda t,a:.38*mf(t*20,a)+.5*(1-smooth(0,.4,t))+.42*patch(2*t,a,2))
    # The strap across the chest, from his left shoulder to his right hip
    P=[]
    for t,x_,w,d,o in ((1.0,-3.0,4.3,3.2,.3),(.92,-2.9,6.8,3.5,.2),(.835,-2.2,9.3,3.7,.1),(.74,-1.2,9.25,3.8,.15),(.65,-.2,8.8,3.75,.2),(.56,.8,6.3,3.75,.35),(.46,1.8,5.2,3.55,.4),(.37,2.7,4.7,3.45,.35),(.30,3.4,4.5,3.4,.25)):
        p,x,y=ring(t,1,1,o);c_=x_/w;P.append(p+x*x_+y*(d*(1-c_*c_)**.5+.42))
    m.line=.2;m.tube('band2',curve(P,3),[(.75,.3)]*25,8,up=hy0);m.line=.45
    m.ref=(-sp,unit(cx-sp*cx.dot(sp)))
    # Arms
    cy=unit(np.cross(sp,cx))
    for s,q in (('L',-1),('R',1)):
        sh,el,wr,ha=J['sh'+s],J['el'+s],J['wr'+s],J['ha'+s]
        sh=sh-cx*q*.15-sp*.1
        m.tube('mantle',[sh-cx*q*1.5,sh,lerp(sh,el,.3),lerp(sh,el,.5)],[2.2,2.45,2.5,2.4],16,dark=lambda t,a:.25*t)
        m.tube('skirt',[lerp(sh,el,.4),lerp(sh,el,.55),lerp(sh,el,.68)],[2.3,2.35,2.4],16)
        q2=curve([lerp(sh,el,.55),el,lerp(el,wr,.55)],4)
        m.tube('hose',q2,list(np.linspace(1.9,1.6,len(q2))),16,shape=lambda i,a:1-.07*crease(i*.8+.4*sin(a)),dark=lambda t,a:.3*smooth(.55,1,t)+.45*patch(1.5*t,a,3+q))
        w0=lerp(el,wr,.42);w1=wr
        m.tube('bracer',[w0,lerp(w0,w1,.12),lerp(w0,w1,.9),w1+unit(wr-el)*.3],[1.8,1.95,1.6,1.65],14)
        for t in (.12,.5,.88): m.tube('strap',[lerp(w0,w1,t-.05),lerp(w0,w1,t+.05)],[2.0-.42*t]*2,14)
        HN=1.0;d=unit(lerp(unit(wr-el),unit(ha-wr),.6))*HN;sd=unit(cx*q-unit(d)*unit(d).dot(cx*q))*HN;f=np.cross(sd,unit(d))*q
        pc=wr+d*1.25
        m.oval('hand',pc,(f,sd,d),(1.75,1.05,1.95),12,6)
        for i in range(4):
            o=pc+f*(.95-.62*i)+d*1.1;e=o+d*(2.4-.25*abs(i-1.3))-sd*(.35+.12*i)
            m.tube('hand',[o,lerp(o,e,.55)+sd*.12,e],[.72,.68,.55],8)
        o=pc+f*1.1-d*.3;m.tube('hand',[o,o+f*.8+d*.7,o+f*.95+d*1.7],[.9,.82,.6],8)
    m.ref=(sp,m.ref[1])
    # Head
    hd=J['head'];f=J['hatf']-hd;f=unit(f*A(1,1,.0)+up*.02);f=unit(lerp(f,unit(np.cross(up,cx)),.25));hx=unit(np.cross(f,up));hz=np.cross(hx,f)
    if 'hdf' in J:   # the head's true frame: points 10 before it and 10 above it
        f=unit(J['hdf']-hd);hz=unit(J['hdu']-hd);hx=unit(np.cross(f,hz));hz=np.cross(hx,f)
    tilt=.16 if 'hdf' in J or 'bowF' in J else .16+min(np.arcsin(np.clip(unit(J['hatf']-J['head'])[2],-1,1))-.40,0);   # a bowed head
    f,hz=f*cos(tilt)+hz*sin(tilt),hz*cos(tilt)-f*sin(tilt)
    # A bowed head (searching a body, creeping out of a bush); 0 in every upright pose
    nod=0. if 'bowF' not in J or 'hdf' in J else max(0,.27-np.arcsin(np.clip(unit(J['hatf']-J['hatb'])[2],-1,1)));f,hz=f*cos(nod)-hz*sin(nod),hz*cos(nod)+f*sin(nod)
    c=lerp(hd,(J['shL']+J['shR'])/2+up*8.+f*2.2,.5*max(0,1-nod/.85))
    if 'hqc' in J: c=J['hqc'];f=unit(J['hqf']-c);hz=unit(J['hqu']-c);hx=unit(np.cross(f,hz));hz=np.cross(hx,f)
    m.hq=(c,f,hz);HS=1.12;at=lambda i,j,k:c+(hx*i+f*j+hz*k)*HS;ax=(hx,f,hz)
    m.line=.2
    m.tube('skin',[neck-sp*1.2,lerp(neck,c,.5)-f*.4,at(0,-.5,-2)],[2.3,1.95,2.],14)
    if face is not None:
        face(m)
    else:
        m.loft('skin',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((1.35,-4.15,.75,.7),(1.05,-3.7,1.45,1.5),(.6,-2.6,2.1,2.35),(.3,-1.2,2.5,2.85),(.1,.3,2.68,3.05),(-.1,1.8,2.65,3.),(-.2,3.,2.1,2.4))],22,dark=lambda t,a:.14*smooth(.55,.75,t))
        m.loft('skin',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((2.7,.7,.32,.4),(3.15,-.2,.42,.55),(3.25,-.85,.62,.6),(2.7,-1.25,.5,.4))],10)
        for q in (-1,1):
            m.oval('eye',at(q*1.05,2.85,.3),ax,(.5,.3,.3),8,4)
            m.tube('hair',[at(q*.5,3.15,1.2),at(q*1.2,3.05,1.25),at(q*1.95,2.45,1.05)],[.2,.27,.14],8)
            m.tube('hair',[at(q*.05,3.45,-1.65),at(q*.8,3.15,-1.8),at(q*1.45,2.7,-2.35)],[.24,.26,.1],8)
            m.oval('skin',at(q*2.7,.1,-.2),ax,(.35,.6,.95),8,5)
            # hair at the sides
            m.tube('hair',[at(q*2.35,.2,1.7),at(q*2.7,-.5,.5),at(q*2.7,-1.1,-1.2),at(q*2.2,-1.8,-3.)],[1.,1.15,1.2,.8],12)
        m.oval('lip',at(0,2.75,-2.25),ax,(.62,.35,.2),8,4)
        m.loft('hair',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((2.1,-5.1,.3,.3),(2.2,-4.3,1.,.9),(2.45,-3.3,1.15,.85),(2.65,-2.8,.85,.55))],10)
        m.loft('hair',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((-1.9,-3.6,1.6,1.1),(-1.5,-2.4,2.5,1.9),(-1.1,-.5,2.85,2.5),(-.7,1.4,2.9,2.9),(-.5,2.6,2.6,2.8))],18)
    m.line=.42
    # The bycocket: brim to a beak in front, turned up behind
    def brim(a,r,lift):
        fr=max(cos(a),0);bk=max(-cos(a),0);sd=abs(sin(a))
        return at(sin(a)*r*(3.2-1.3*fr**3*(r-.72)/.28*(r>.72)),cos(a)*r*(3.15+1.7*fr**3*(r-.55)/.45*(r>.55)+.5*bk),2.05+lift+(r-.75)*(-1.2*sd**2-.2*bk-2.4*fr**2))
    n0=len(m.v);N=16;rows=[(.72,0),(.88,0),(1.,.05),(1.1,.28),(1.02,.42),(.88,.42),(.72,.5)]
    for i,(r,l) in enumerate(rows):
        for j in range(N):
            m.v.append(brim(tau*j/N,r,l));m.t.append((99+3*sin(tau*j/N)*r,3*cos(tau*j/N)*r,l));m.d.append(0.);m.w.append(.35)
            if i: b0=n0+i*N;l_,r_=b0+j,b0+(j+1)%N;m.f.append((l_-N,l_,r_,r_-N));m.m.append('brim')
    m.loft('hat',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((-.1,1.8,2.8,3.15),(-.15,2.9,2.7,3.05),(-.25,3.8,2.45,2.8),(-.35,4.5,1.95,2.3),(-.4,4.95,1.3,1.6),(-.4,5.15,.65,.8),(-.4,5.2,.1,.1))],22,shape=lambda i,a:1-.05*crease(1.5*a+i*.5+.4))
    m.loft('band',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((-.1,2.0,2.86,3.2),(-.15,2.4,2.88,3.22),(-.2,2.8,2.8,3.15))],22)
    g0=at(2.8,.9,2.6);g2=lerp(J['fe1'],at(3.6,-5.6,7.6),.5);g1=lerp(g0,g2,.5)+hz*1.1;fc=curve([g0,g1,g2],6)
    m.line=.12;m.tube('feather',fc,[(.3+.75*sin(pi*min(1,(i/(len(fc)-1))**.8*.93+.05)),.5) for i in range(len(fc))],10,up=np.cross(f,hz));m.line=.4
    # Staff, bow, quiver
    a,b=J['bow0'],J['bow2'];a,b=lerp(a,b,-.01),lerp(a,b,1.042)   # the fit stops short of the tips
    T=np.linspace(0,1,41);m.tube('staff',[lerp(a,b,t) for t in T],[.9+.07*sin(t*23)+.06*sin(t*61+1) for t in T],12,length=75)
    for t in (.42,): m.tube('leather',[lerp(a,b,t),lerp(a,b,t+.03)],[1.03,1.03],12)
    ch=lerp(J['shL'],J['shR'],.5);loc=lambda x,y,z:ch+cx*x+cy*y+sp*z
    t0,g,t1=loc(-8.6,1.8,12),loc(1.6,-5.2,-6.5),loc(11.,-2.,-26)
    bw=curve([t0,loc(-6.6,-2.2,9.),loc(-2.2,-5.1,1.),g,loc(5.2,-5.2,-13.5),loc(9.2,-3.7,-21.5),t1],5)
    slung=J['bowF'][0]<.5 if 'bowF' in J else True   # the bow is on his back, not in his hand
    if slung: m.tube('bow',bw,[.3+.36*sin(pi*i/(len(bw)-1)) for i in range(len(bw))],10)
    if slung: m.tube('strap',[bw[len(bw)//2-2],bw[len(bw)//2+2]],[.95,.95],10)
    m.line=.1
    if slung: m.tube('string',[t0,loc(-3.8,-5.,4.5),loc(5.8,-5.6,-13),t1],[.14]*4,6)
    m.line=.4
    q0,q1=J['qu0'],lerp(J['qu1'],J['qu2'],.15);q0=lerp(q0,loc(-2.4,-6.2,-10.5),.6);q1=lerp(q1,loc(5.4,-6.2,4.5),.6);q1=lerp(q0,q1,.8);q0=lerp(q0,q1,.12);qd=unit(q1-q0)
    m.tube('quiver',[q0-qd*.3,q0,lerp(q0,q1,.5),lerp(q0,q1,.95),q1],[.95,1.1,1.25,1.4,1.35],16)
    for t in (.12,.86): m.tube('strap',[lerp(q0,q1,t),lerp(q0,q1,t+.08)],[1.38+.25*t]*2,16)
    qx=unit(np.cross(qd,cy));qy=np.cross(qd,qx)
    for i in range(6):
        o=q1+qx*1.25*cos(i*1.05)+qy*1.25*sin(i*1.05)-qd;e=o+qd*(6.6+.7*((i*7)%3))+qx*1.1*cos(i*1.05)+qy*.6*sin(i*1.05)+qx*.25*cos(i*1.05)+qy*.25*sin(i*1.05)
        m.line=.0;m.tube('fletch',[o,e],[.2,.2],6);m.line=.22
        for k in range(3):
            v=qx*cos(k*tau/3+i)+qy*sin(k*tau/3+i)
            m.tube('fletch',[lerp(o,e,.42),lerp(o,e,.6)+v*.4,lerp(o,e,.92)+v*.42,e],[(.25,.7),(.25,1.),(.25,.95),(.2,.6)],6,up=np.cross(v,qd))
    return m

def joints(z,job):
    """Solved joints of ANIM_FRAME; those a pose does not have are left out."""
    return {str(n):p.astype(float) for n,p in zip(z['names'],z[job]) if np.isfinite(p).all()}
def build(J):
    from model_sword import add_arrow
    from add_bow import add_bow,add_purse
    m=add_arrow(body(J),J);m.t=np.array(m.t,float);fi={i for f,n in zip(m.f,m.m) if n in('mantle','tunic','skirt','hat','hose','brim') for i in f};m.t[sorted(fi)]*=1.7;m.t=list(m.t);add_bow(m,J);add_purse(m,J);return m

figure=build
