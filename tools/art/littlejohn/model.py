"""Little John in the original's costume, built round the fitted joints (the manner of robin/model.py). x right, y forward, z up; 1 = one original pixel."""
from math import cos,sin,pi,tau,radians
import numpy as np
A=lambda *v:np.array(v,float)
def unit(v): return v/max(np.linalg.norm(v),1e-9)
def lerp(a,b,t): return a+(b-a)*t
# Flat faces round a part. A face, not a corner, looks to the side and to the front.
FACES={'hose':6,'sleeve':6,'boot':6,'cuff':6,'skirt':8,'panel':8,'trim':8,'tunic':8,'cape':8,'belt':8,'bracer':6,'strap':6,'leather':6,'pouch':4,'hand':4,'sole':4,'hair':8}
def flat(n,a): return 1.03*(pi/n/sin(pi/n)*cos(pi/n))**.0*(1+.35/n)*cos(pi/n)**.6/cos((a+pi/n)%(tau/n)-pi/n)
PLUMP=.38
class Mesh:
    def __init__(s): s.v=[];s.f=[];s.m=[];s.t=[];s.d=[];s.w=[];s.k=0;s.line=.55   # d: painted shade, 0..1; w: width of the dark outline; line: the width in use
    def loft(s,mat,rings,sides=20,closed=True,shape=None,dark=None,length=None,move=None,paint=None):
        n0=len(s.v);s.k+=1;far=0;o=s.k*17.3;F=FACES.get(mat)
        if F: sides=2*F*max(1,round(sides/(2*F)))
        g=PLUMP*s.line/.55;rings=[(p,x*(1+g/max(np.linalg.norm(x),.6)),y*(1+g/max(np.linalg.norm(y),.6))) for p,x,y in rings]   # as wide as the original with its dark edge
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
def body(J,mesh_type=Mesh,portrait=None,arm=None):
    m=mesh_type();m.press=0.;up=A(0,0,1);J={k:np.asarray(v,float) for k,v in J.items()}
    hc=(J['hiL']+J['hiR'])/2;sc=(J['shL']+J['shR'])/2;bz=unit(sc-hc);lie=1-smooth(cos(radians(65)),cos(radians(28)),bz[2]);UP=up
    thm=(unit(J['knL']-J['hiL'])+unit(J['knR']-J['hiR']))/2;curl=lie*(1-smooth(.1,.75,-thm.dot(bz)));up=unit(lerp(up,bz,lie))
    px=unit(J['hiR']-J['hiL']);cx=unit(J['shR']-J['shL']);H=np.linalg.norm(sc-hc)
    # The skirt hangs from the hips: down lies between the world's and the body's, more the body's when he bends.
    down=unit(lerp(-UP,unit(-bz+.55*(1-curl)*thm),max(lie,.45)))
    def ring(t,w,d,off=0,tw=None):
        """Across the body at height t: 0 the hips, 1 the shoulders."""
        z=bz if t>0 else -down;x=unit(lerp(px,cx,np.clip(t if tw is None else tw,0,1)));y=unit(np.cross(z,x));x=np.cross(y,z)
        return (hc+z*H*t+y*off,x*w,y*d)
    m.ref=(-bz,unit(px-bz*px.dot(bz)))
    # Legs: green hose, high boots with a turned-down cuff
    for s in 'LR':
        h,k,a,t=J['hi'+s],J['kn'+s],J['an'+s].copy(),J['to'+s].copy()
        w=max(lie,smooth(.75,.95,abs(unit(t-a)[2])));fu=unit(lerp(UP,unit(k-a),w));v=t-a;foot=unit(v-UP*v[2]*.4*(1-w)-fu*v.dot(fu)*.4*w)
        Q_=[h+up*1.5,lerp(h,k,.45),k,lerp(k,a,.3),lerp(k,a,.6)];q=[lerp(u,v_,i/5) for u,v_ in zip(Q_,Q_[1:]) for i in range(5)]+[Q_[-1]]
        r=np.interp(np.linspace(0,1,len(q)),[0,.25,.5,.75,1],[2.7,2.2,1.95,1.9,1.6])
        m.tube('hose',q,[(x,x*1.05) for x in r],24,shape=lambda i,a:1.02-.07*crease(i*.62+.5*sin(a+1))*(.4+.6*smooth(.35,.5,i/20)),dark=lambda t,a:.5*crease(t*12.4+.8*sin(a+1))+.3*smooth(.6,.8,t)+.2*crease(1.5*a+3*t))
        c=lerp(k,a,BOOT_TOP);low=a+fu*.2
        m.tube('boot',[c,lerp(c,low,.3),lerp(c,low,.62),lerp(c,low,.85),low,a-fu*1.2],[2.15,2.05,1.75,1.75,2.0,2.05],18,dark=lambda t,a:.7*(1-smooth(0,.5,t))+.02+.45*crease(t*7+.6*sin(a))+.2*crease(1.5*a+2*t))
        m.tube('cuff',[lerp(c,low,t) for t in (-.12,-.05,.05,.12,.17,.26,.35)],[2.4,3.1,3.0,2.45,2.9,2.8,2.0],18,shape=lambda i,a:1+.07*sin(3*a+1)+.05*sin(7*a),dark=lambda t,a:.5*smooth(.5,1,t)-.25+.7*max(0,1-abs(t-.5)/.13)+.25*crease(3.5*a))
        fz=unit(np.cross(np.cross(foot,fu),foot));side=np.cross(foot,fz);heel=a-foot*2.7-fz*1.5
        F_=[(-.1,1.1,1.,.2),(.7,1.9,2.,.6),(2.6,2.,2.2,.8),(5.6,2.05,1.8,.4),(8.8,2.0,1.2,-.1),(11.2,1.55,.8,-.2),(11.9,1.,.5,-.25)]
        m.loft('boot',[(heel+foot*y+fz*(z+1.15),side*w_,fz*hh) for y,w_,hh,z in F_],16,dark=lambda t,a:.25*(1-smooth(0,.5,t))-.15*t)
        m.loft('sole',[(heel+foot*y+fz*(-.2),side*(w_+.12),fz*.42) for y,w_,hh,z in F_],16)
    torso=len(m.v)
    # Skirt: yellow-green before, dull olive behind; brown hem
    th=[lerp(J['hi'+s],J['kn'+s],.42) for s in 'LR'];hy=np.cross(-down,px)
    fr=max([(p-hc).dot(hy) for p in th]+[1.5])+4.6;bk=max([-(p-hc).dot(hy) for p in th]+[1.5])+4.2
    fold=lambda i,a:1.03-(.012+.026*i)*(crease(4.5*a+.3)+.7*crease(3.5*a+1.9));front=lambda a:sin(a)>.33
    S=[(.30,6.2,4.6),(.12,6.8,5.),(-.08,7.3,5.4),(-.27,7.9,5.9)]
    S=[tuple(lerp(a,b,curl) for a,b in zip(p,q)) for p,q in zip(S,[(.30,6.9,5.),(.12,7.4,6.6),(-.12,7.,6.8),(-.31,5.4,5.)])]
    R=[]
    for i,(t,w,d) in enumerate(S):
        u=(i/3)**1.4*(1-curl)**.5;dd=max(d,lerp(d,(fr+bk)/2,u));R.append(ring(t,w,dd,(fr-bk)/2*u,0 if t<.2 else None))
    p,x,y=R[-1];R=straight(R,3);m.loft('skirt',R,56,shape=lambda i,a:fold(i/3,a),dark=lambda t,a:.3*(1-smooth(0,.3,t))+.3*t*(crease(4.5*a+.3)+.7*crease(3.5*a+1.9)),paint=lambda i,a:'panel' if front(a) else 'skirt')
    if curl>.5: m.loft('skirt',[(p-down*.6+down*4.5*sin(t),x*max(cos(t),.05),y*max(cos(t),.05)) for t in np.linspace(0,1.55,9)],56,shape=lambda i,a:fold(3,a),dark=lambda t,a:.12*(crease(4.5*a+.3)+.7*crease(3.5*a+1.9)))   # bent double: the seat, round under the cloth
    else: m.loft('trim',[(p-down*.2,x*1.01,y*1.01),(p+down*.3,x*1.035,y*1.035),(p+down*2.0,x*1.04,y*1.04),(p+down*2.15,x*.97,y*.97)],56,shape=lambda i,a:fold(3,a),closed=lie<=0)
    # Over a lifted thigh the skirt lies on it.
    for s in 'LR':
        h,k=J['hi'+s],J['kn'+s];t=unit(k-h);g=1-smooth(.35,.85,t.dot(down))
        if g>.02:
            e=.12+.40*g;fo=lambda i,a:1.02-.05*(crease(2.5*a+i*.2)+.7*crease(1.5*a+1.9))
            m.tube('panel',[h-t*1.5,h+t*1.,lerp(h,k,e*.6),lerp(h,k,e)],[(3.7,3.9),(4.,4.2),(4.05,4.3),(4.05,4.3)],24,shape=fo,dark=lambda t_,a:.25*crease(2.5*a+.3),paint=lambda i,a:'panel')
            m.tube('trim',[lerp(h,k,e-.02),lerp(h,k,e+.06)],[(4.15,4.4),(4.1,4.35)],24,shape=lambda i,a:fo(3,a))
    # Dark olive tunic, belt, buckle, pouch
    body=straight([ring(.28,6.2,4.9,-.4),ring(.45,6.1,5.0,-.5),ring(.62,7.2,5.7,-.6),ring(.8,7.6,5.7,-.6),ring(1.,5.5,4.4,-.4)],4)
    tf=lambda i,a:crease(2*a+i*.33)+.8*crease(3*a-i*.42+1)+.5*crease(i*.55+.8*sin(a))
    m.loft('tunic',body,44,shape=lambda i,a:1.03-.04*tf(i,a),dark=lambda t,a:.26*tf(t*20,a)+.04)
    m.loft('belt',[ring(.275,6.4,5.1,-.4),ring(.30,6.6,5.3,-.4),ring(.35,6.55,5.3,-.4),ring(.37,6.3,5.1,-.4)],32)
    b=ring(.325,1,1,-.4);ax=(b[1],b[2],bz);fp=b[0]+b[2]*5.4
    m.tube('brass',[fp+b[1]*x+bz*z for x,z in ((-1.2,-.95),(1.2,-.95),(1.2,.95),(-1.2,.95),(-1.2,-.95))],.32,8);m.oval('brass',fp+b[1]*2.6-b[2]*.1,ax,(.5,.3,.7),8,4)
    q=b[0]-b[1]*4.7+b[2]*4.7-bz*3.;m.oval('pouch',q,ax,(2.1,1.7,3.));m.oval('strap',q+bz*1.6+b[2]*.15,ax,(2.1,1.7,1.0))
    # The shoulder cape: a cone from the neck over the shoulders, lower in the middle before and behind, over the upper arms
    lift={s:unit(J['el'+s]-J['sh'+s]) for s in 'LR'};cy=unit(np.cross(bz,cx))
    mf=lambda i,a:crease(2.5*a+i*.10)+.8*crease(3.5*a-i*.16+1.1)+.5*crease(i*.42+.9*sin(2*a+.5))
    C_=[ring(.66,7.3,6.2,-.6,1),ring(.82,7.8,6.5,-.8,1),ring(.96,7.7,6.2,-.9,1),ring(1.06,6.2,5.3,-.8,1),ring(1.15,4.7,4.3,-.7,1),ring(1.2,3.2,3.4,-.4,1)]
    rag=lambda a,k:.34*sin(3*a+k)+.22*sin(8*a+2.1*k)+.10*sin(17*a+.7*k)   # the uneven lower rim
    calm=lambda a:1 if sin(a)>0 else .3
    def drop(i,a):
        g=1-smooth(0,14,i);side=abs(cos(a));return bz*g*(2.2*side**1.5-(2.4 if sin(a)>0 else 1.0)*(1-side)**1.5+rag(a,1.))
    m.loft('cape',straight(C_,4),64,shape=lambda i,a:1.03-.035*mf(i,a)*(1-i/26)*calm(a)+.035*(1-smooth(0,3,i)),dark=lambda t,a:.26*mf(t*20,a)*calm(a)+(.35*(1-smooth(0,.35,t))+.3*smooth(.75,.97,abs(sin(a)))*(1-smooth(.45,.8,t)))*(1 if sin(a)>0 else .3)-.22*smooth(.35,.65,t)+.12,move=drop)
    # the hood lying round the neck, open before, its dark inside showing behind
    nk=sc+bz*H*.27+cy*.2;R=[]
    pts=[]
    for i in range(13):
        a=lerp(-pi*1.12,pi*.12,i/12);b_=(1-sin(a))/2;pts.append(nk+cx*cos(a)*4.3+cy*(sin(a)*4.3-1.0)+bz*(-3.2+2.9*b_))
    m.tube('cape',pts,[(.9+.55*sin(pi*i/12))*(1.) for i in range(13)],14,dark=lambda t,a:.1+.2*crease(t*14))
    m.loft('lining',[(nk-cy*1.6-bz*1.9,cx*3.9,unit(cy-bz*.3)*3.6),(nk-cy*1.6-bz*1.6,cx*3.8,unit(cy-bz*.3)*3.5)],20)
    # laces before
    for t,w in ((1.0,1.1),(.86,1.3),(.72,1.1)):
        b=ring(t,1,1);d_=np.interp(t,[.6,.8,.95,1.09,1.3],[5.7,6.4,6.1,5.4,3.9]);p=b[0]+b[2]*(d_-.05)-bz*1.2
        m.line=.15;m.tube('lace',[p-b[1]*w+bz*.5,p+b[2]*.35,p+b[1]*w-bz*.4],.33,8);m.line=.55
    # The staff on his back lies on the clothes: whatever would stand out behind it is pressed in.
    staff='bow0' in J
    if staff: a,b=J['bow0'],J['bow2'];u=unit(b-a);n=-cy+u*cy.dot(u)
    if staff and np.linalg.norm(n)>.9:
        n=unit(n);l=np.cross(n,u);V=np.array(m.v[torso:]);r=V-a;mid=(sc+hc)/2-a;deep=-mid.dot(n)
        if 1.5<deep<11 and abs(mid.dot(l))<7 and 5<mid.dot(u)<np.linalg.norm(b-a)-5:
            e=r@n+.25+(r@l/6)**2*2.;e=np.where((r@u>0)&(r@u<np.linalg.norm(b-a)),3.2*np.tanh(np.clip(e,0,None)/3.2),0)*smooth(1.5,3,deep)*np.array([smooth(.58,.8,h) for h in (V-hc)@bz/H]);m.press=e.max();m.v[torso:]=list(V-n*e[:,None])
    m.ref=(-bz,unit(cx-bz*cx.dot(bz)))
    # Arms
    for s,q in (('L',-1),('R',1)):
        sh,el,wr,ha=J['sh'+s],J['el'+s],J['wr'+s],J['ha'+s];ud=unit(el-sh)
        # its part over the arm: straight from the neck to the shoulder, straight down the arm, standing off a little at the rim
        C=[sh-cx*q*5.4+bz*2.5,sh-cx*q*1.9+bz*1.15,sh-cx*q*1.2+bz*.5+ud*1.0,lerp(sh,el,.26)-cx*q*.75,lerp(sh,el,.47)-cx*q*.35];cr_=[2.2,3.15,3.5,3.45,3.95]
        C=[lerp(u,v,i/4) for u,v in zip(C,C[1:]) for i in range(4)]+[C[-1]];cr_=list(np.interp(np.linspace(0,4,17),range(5),cr_))
        m.tube('cape',C,cr_,24,shape=lambda i,a:1.02-.03*crease(2.5*a+i*.1)*smooth(4,16,i),dark=lambda t,a:.3*smooth(.62,1,t)-.06+.10*crease(2.5*a+1),move=lambda i,a:ud*rag(a,3.+q)*1.5*smooth(12,16,i))
        d0=unit(wr-el)
        if arm:
            arm(m,sh,el,wr)
        else:
            q2=curve([lerp(sh,el,.3),lerp(sh,el,.75),el,lerp(el,wr,.6)],4)
            m.tube('sleeve',q2,list(np.linspace(1.75,1.55,len(q2))),18,shape=lambda i,a:1-.07*crease(i*.8+.4*sin(a)),dark=lambda t,a:.35*(1-smooth(0,.35,t))+.15*crease(t*9+.4*sin(a)))
            w0=lerp(el,wr,.46);w1=wr
            m.tube('bracer',[w0,lerp(w0,w1,.12),lerp(w0,w1,.9),w1+d0*.4],[1.9,2.0,1.75,1.8],16)
            for t in (.1,.5,.9): m.tube('strap',[lerp(w0,w1,t-.06),lerp(w0,w1,t+.06)],[2.06-.28*t]*2,16)
        d=unit(lerp(d0,unit(ha-wr),.6));sd=unit(cx*q-d*d.dot(cx*q));f=np.cross(sd,d)*q
        pc=wr+d*1.5
        m.oval('hand',pc,(f,sd,d),(2.1,1.35,2.1),12,6)
        for i in range(4):
            o=pc+f*(1.05-.7*i)+d*1.2;e=o+d*(2.0-.25*abs(i-1.3))-sd*(.9+.12*i)
            m.tube('hand',[o,lerp(o,e,.55)+sd*.12,e],[.8,.76,.62],8)
        o=pc+f*1.2-d*.3;m.tube('hand',[o,o+f*.9+d*.7,o+f*1.05+d*1.8],[1.,.9,.66],8)
    m.ref=(bz,m.ref[1])
    (portrait or head)(m,J,sc,bz,H,nk,cx,cy)
    m.line=.4
    if not staff: return m
    a,b=J['bow0'],J['bow2'];T=np.linspace(0,1,49);onback=lambda t:min(m.press,1)*(lambda h:smooth(.2,.5,h)*(1-smooth(1.0,1.35,h)))((lerp(a,b,t)-hc).dot(bz)/H)
    m.tube('staff',[lerp(a,b,t) for t in T],[.78+.08*sin(t*23)+.06*sin(t*61+1) for t in T],12,length=85,dark=lambda t,a_:1.15*onback(t),paint=lambda i,a_:'staffd' if onback(i/48)>.6 else 'staff')
    return m

def head(m,J,sc,bz,H,nk,cx,cy):
    # Head: brown hair cropped above the ears, bare temples and nape, heavy brows, a moustache that hangs down to the chin
    hd=J['head'];f=unit(J['hdf']-hd);hz=unit(J['hdu']-hd);hx=unit(np.cross(f,hz));hz=np.cross(hx,f);f,hz=f*cos(TILT)+hz*sin(TILT),hz*cos(TILT)-f*sin(TILT)   # the fit's soft head looks lower than his face
    HS=1.03;at=lambda i,j,k:hd+(hx*i*.72+f*(j+HY)+hz*(k+HZ))*HS;ax=(hx,f,hz)
    m.line=.2
    nb=sc+bz*H*.16;m.tube('neck',[nb,lerp(nb,at(0,-.6,-2),.6)-f*.2,at(0,-.7,-1.6)],[2.3,1.9,1.9],14)
    m.loft('skin',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((1.35,-4.6,1.0,.9),(1.1,-4.1,1.57,1.7),(.6,-2.8,2.02,2.5),(.2,-1.2,2.29,2.95),(.0,.3,2.43,3.15),(-.1,1.8,2.38,3.1),(-.2,3.,2.07,2.7),(-.2,3.7,1.4,1.8))],22,dark=lambda t,a:.22*smooth(.35,.95,abs(cos(a)))+.22*(1-smooth(.1,.4,t)))
    m.loft('nose',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((2.7,.9,.38,.45),(3.25,-.1,.55,.65),(3.4,-.85,.85,.75),(2.8,-1.35,.65,.45))],10)
    for q in (-1,1):
        m.oval('white',at(q*1.15,2.75,.3),ax,(.36,.26,.15),10,5);m.oval('socket',at(q*1.3,2.45,.42),ax,(.95,.45,.62),10,6);m.oval('eye',at(q*1.12,3.,.28),ax,(.24,.14,.24),8,4)
        m.tube('brow',[at(q*.35,3.35,.95),at(q*1.25,3.15,1.35),at(q*2.15,2.3,1.05)],[.34,.44,.26],8)
        m.tube('beard',[at(q*.0,3.6,-1.75),at(q*1.0,3.35,-1.95),at(q*1.95,2.65,-2.8),at(q*2.05,2.3,-3.9),at(q*1.9,2.2,-4.7)],[.46,.62,.68,.55,.25],10)
        m.oval('skin',at(q*2.75,.0,-.3),ax,(.4,.7,1.05),8,5)
        # the fringe along the temple
        m.tube('fringe',[at(q*2.8,1.6,1.7),at(q*2.95,.75,1.1),at(q*2.9,-.4,.9),at(q*2.5,-1.9,1.1)],[.3,.6,.7,.55],10)
    m.oval('beard',at(0,2.35,-4.15),ax,(1.55,1.15,1.25),12,6)
    m.oval('lip',at(0,2.75,-2.55),ax,(.7,.35,.2),8,4)
    m.loft('temple',[(at(0,j,k),hx*w*.9,f*d) for j,k,w,d in ((.0,1.5,2.78,3.2),(.05,2.3,2.8,3.2),(.05,3.0,2.6,3.0),(-.1,3.4,2.3,2.7))],22)
    m.loft('hair',[(at(0,j,k),hx*w*.92,f*d) for j,k,w,d in ((-1.6,.6,1.9,1.85),(-1.25,1.5,2.6,2.25),(-1.05,2.3,2.88,2.45),(-.8,3.0,2.75,2.65),(-.6,3.5,2.35,2.5),(-.5,3.95,1.4,1.7),(-.5,4.05,.3,.5))],20,shape=lambda i,a:1-.04*crease(3.5*a+i*.5))
    m.tube('collar',[nk+cx*3.+cy*2.2-bz*1.4,nk+cx*1.5+cy*3.8-bz*2.7,nk+cy*4.2-bz*3.2,nk-cx*1.5+cy*3.8-bz*2.7,nk-cx*3.+cy*2.2-bz*1.4],[.5,.65,.7,.65,.5],10)

BOOT_TOP,HY,HZ,TILT=.34,.8,1.,.2
def joints(z,job): return {str(n):p.astype(float) for n,p in zip(z['names'],z[job]) if np.isfinite(p).all()}
def cloak(J):
    """Hidden under a leaf-coloured cloak (the pose has the joint 'clk', the middle of it on the ground)."""
    m=Mesh();o=J['clk'];x,y,z=A(1,0,0),A(0,1,0),A(0,0,1);m.ref=(-z,x);m.line=.55
    R=straight([(o+z*h+y*q,x*w,y*d) for h,w,d,q in ((0,16.6,11.,0),(1.4,16.,10.4,0),(2.6,14.7,9.5,0),(5.,14.,9.2,0),(12,13.4,8.7,0),(30,13.1,8.5,0),(47,13.,8.3,0),(54,12.9,8.1,0),(58,11.3,7.,.2),(59.5,5.,4.6,1.4))],4)
    n=len(R)-1;f=lambda i,a:crease(1.5*a+.8)+.7*crease(2.5*a+i*.03)
    box=lambda a:1/max(abs(cos(a))**3.2+abs(sin(a))**3.2,1e-3)**(1/3.2)*.97
    slit=lambda a:max(0,1-abs((a-pi/2))/.16)
    m.loft('cloak',R,72,paint=lambda i,a:'hem' if i<=6 else 'cloak',shape=lambda i,a:box(a)*(1-.035*f(i,a)*(1-i/n)-.04*slit(a)*(1-smooth(12,24,i))),dark=lambda t,a:.22*f(t*n,a)-.45*(1-smooth(0,.10,t))-.18*smooth(.72,.85,t)+.2*slit(a)*(1-smooth(.3,.8,t))+.55*smooth(-.35,.95,cos(a))*0+.12*crease(t*26+.7*sin(2*a)+.4*sin(5*a)),
           move=lambda i,a:z*(4.5*max(0,1-abs(a-pi/2)/.2)*(1-smooth(0,5,i))+.5*sin(6*a)*(1-smooth(0,6,i))))
    c=o+z*62+y*3.2
    m.loft('cloak',[(c+y*b+z*h,x*w,y*d) for h,w,d,b in ((-5.5,4.9,4.4,-1.2),(-3,4.8,5.,-.8),(0,4.5,5.5,-.2),(2.5,4.3,5.3,.2),(4.6,3.5,4.5,.4),(6.0,2.2,3.0,.6),(6.6,.3,.6,.7))],24,shape=lambda i,a:1-.05*crease(2.5*a+i*.6),dark=lambda t,a:.2*crease(t*8+sin(a))-.1)
    m.line=.25;h=c+y*3.4-z*2.6
    m.oval('lining',h+y*.5+z*.3,(x,y,z),(3.2,1.9,2.6));m.oval('face',h+y*.9-z*.1,(x,y,z),(1.9,1.7,2.1));m.oval('face',h+y*2.5+z*.2,(x,y,z),(.5,.6,.7),8,5)
    for q in (-1,1): m.tube('fringe',[h+y*2.9-z*.9,h+x*q*1.1+y*2.6-z*1.3,h+x*q*1.7+y*2.-z*2.4],[.35,.45,.2],8)
    # leaves and twigs sewn on, thickest at the hem
    g=np.random.default_rng(3);m.line=.0
    for k in range(190):
        a=g.uniform(0,2*pi);t=g.uniform()**2.2*50+.8;i=np.interp(t,[0,1.6,5,12,30,47,53],[15.4,15.6,14.2,13.4,13.1,13.,11.8]);j=np.interp(t,[0,1.6,5,12,30,47,53],[9.9,10,9.3,8.7,8.5,8.3,7.6])
        if abs(a-pi/2)<.25 and t<8: continue
        n_=unit(x*cos(a)/i+y*sin(a)/j);p=o+z*t+(x*i*cos(a)+y*j*sin(a))*box(a)*1.01;u=unit(np.cross(n_,z)*g.normal()+z*g.normal());v=np.cross(n_,u);s=g.uniform(.45,.95)
        m.oval(('leaf1','leaf2','leaf3')[int(g.choice(3,p=(.3,.3,.4)))],p,(v,n_,u),(.45*s,.22,1.1*s),6,4)
    return m
def leaves(m,n,seed,spot,size=(.45,.95)):
    """Leaves and twigs sewn on; spot(g) gives a place and the way out from it."""
    g=np.random.default_rng(seed);ln,m.line=m.line,.0
    for k in range(n):
        p,n_=spot(g);z=A(0,0,1);u=unit(np.cross(n_,z)*g.normal()+z*g.normal());v=np.cross(n_,u);s=g.uniform(*size)
        m.oval(('leaf1','leaf2','leaf3')[int(g.choice(3,p=(.3,.3,.4)))],p,(v,n_,u),(.45*s,.22,1.1*s),6,4)
    m.line=ln
def falling(m,J):
    """The leaf cloak being thrown off (joint 'clo': its place on the ground, z the stage): 1 open before, the hood still up; 2 down to the waist; 3 a heap behind his legs. Leaves without, orange-brown within."""
    x0,y0,s=J['clo'];s=round(s);x,y,z=A(1,0,0),A(0,1,0),A(0,0,1);m.ref=(-z,x);m.line=.5
    # height, half width, depth, middle (y), half the opening before (radians)
    R={1:((0,13.8,10.2,-1.5,1.15),(1.6,13.2,9.4,-1.5,1.15),(2.4,12.6,8.8,-1.5,1.15),(8,12.2,8.4,-1.5,1.15),(30,11.6,7.8,-1.2,1.15),(47,12.2,7.4,-.6,1.),(53,11.4,6.6,-.4,.9),(57,7.5,5.,-.2,.75),(59,4.6,4.2,.3,.6)),
       2:((0,13.2,9.2,-3.2,1.3),(1.6,12.6,8.6,-3.4,1.3),(2.4,12.,8.,-3.6,1.3),(8,11.6,7.6,-4.,1.35),(22,10.4,7.2,-4.8,1.4),(34,9.4,6.6,-5.2,1.35),(39,8.8,5.6,-5.,1.15),(41,8.2,4.4,-4.4,1.15)),
       3:((0,9.6,7.4,-6.,1.25),(1.6,9.,6.8,-6.,1.25),(2.4,8.4,6.2,-6.2,1.25),(7,7.2,5.,-6.8,1.25),(11,8.2,6.2,-6.4,1.3),(17,8.,5.8,-6.4,1.3),(21,6.8,4.4,-6.,1.05),(23,5.,2.6,-5.6,1.05))}[s]
    R=[tuple(lerp(np.array(a),np.array(b),k/4)) for a,b in zip(R,R[1:]) for k in range(4)]+[R[-1]];n=len(R)-1;o=A(x0,y0,0);N_=72
    def at(i,a):
        h,w,d,q,g=R[i];u=(a%tau)/tau*2;t=min(u,2-u);inn=u>1;b=pi/2+g+t*(tau-2*g);th=1.1 if inn else 0;box=1/max(abs(cos(b))**2.7+abs(sin(b))**2.7,1e-3)**(1/2.7)
        f=1-.04*(crease(2.5*b+i*.05)+.7*crease(4*b+1))*(1-i/n*.5)
        return o+z*(h+.5*sin(5*b)*(1-smooth(0,6,i)))+y*q+(x*(w*f*box-th)*cos(b)+y*(d*f*box-th)*sin(b))
    r=lambda i:(o+z*R[i][0]+y*R[i][3],x*R[i][1],y*R[i][2])
    m.loft('cloak',[r(i) for i in range(n+1)],N_,move=lambda i,a:at(i,a)-r(i)[0]-r(i)[1]*cos(a)-r(i)[2]*sin(a),paint=lambda i,a:'inner' if a>pi else 'hem' if i<=6 else 'cloak',dark=lambda t,a:(.0 if a>pi else -.25*(1-smooth(0,.12,t))+.12*crease(t*22+.7*sin(3*a))))
    def spot(g):
        i=int(min(n*g.uniform()**2.,n));a=g.uniform(.04,.96)*pi;p=at(i,a);return p,unit((p-o-y*R[i][3])*A(1,1,0))
    leaves(m,{1:150,2:120,3:70}[s],5,spot)
    if s==1:   # the hood, still over his head
        hd=J['head'];f=unit(J['hdf']-hd);hz=unit(J['hdu']-hd);hx=np.cross(f,hz);c=hd-f*.6+hz*1.4;R2=[(-5.2,5.4,4.6,-.6),(-2.5,4.4,4.4,-.4),(1.,4.1,4.5,-.2),(3.4,3.3,3.8,.2),(5.,1.6,2.6,.5),(5.5,.3,.6,.8)]
        def hood(i,a):   # open at the face
            u=max(0,1-abs((a-pi/2+pi)%tau-pi)/.95);return -f*(3.6*smooth(0,.6,u)*(1-smooth(2.5,4,i)))
        m.loft('cloak',[(c+hz*h+f*q,hx*w,f*d) for h,w,d,q in R2],28,move=hood,dark=lambda t,a:.15*crease(t*7+sin(a)))
    m.line=.55;return m
def figure(J):
    if 'clk' in J: return cloak(J)
    m=body(J);return falling(m,J) if 'clo' in J else m

build=figure   # the name the shared painter (people/paint.py) asks for
