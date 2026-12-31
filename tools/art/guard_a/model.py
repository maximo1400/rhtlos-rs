"""The halberdier (Guard A)  in the original's costume, built round the fitted joints (the manner of robin/model.py). x right, y forward, z up; 1 = one original pixel."""
from math import cos,sin,pi,tau,radians
import numpy as np
A=lambda *v:np.array(v,float)
def unit(v): return v/max(np.linalg.norm(v),1e-9)
def lerp(a,b,t): return a+(b-a)*t
# Flat faces round a part. A face, not a corner, looks to the side and to the front.
FACES={'hose':6,'sleeve':6,'boot':6,'greave':6,'plate':6,'arm':6,'cuff':6,'skirt':8,'tunic':8,'mail':8,'hood':8,'belt':8,'strap':6,'hand':4,'sole':4}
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
def body(J,mesh_type=Mesh):
    m=mesh_type();m.at={};up=A(0,0,1);J={k:np.asarray(v,float) for k,v in J.items()}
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
    # Legs: hose in the light colour, boots to just under the knee with a thick turned-down top
    for s in 'LR':
        h,k,a,t=J['hi'+s],J['kn'+s],J['an'+s].copy(),J['to'+s].copy()
        w=max(lie,smooth(.75,.95,abs(unit(t-a)[2])));fu=unit(lerp(UP,unit(k-a),w));v=t-a;foot=unit(v-UP*v[2]*.4*(1-w)-fu*v.dot(fu)*.4*w)
        Q_=[h+up*1.,lerp(h,k,.45),k,lerp(k,a,.3),lerp(k,a,.6)];q=[lerp(u,v_,i/5) for u,v_ in zip(Q_,Q_[1:]) for i in range(5)]+[Q_[-1]]
        r=np.interp(np.linspace(0,1,len(q)),[0,.25,.5,.75,1],HOSE)
        m.tube('hose',q,[(x,x*1.05) for x in r],24,shape=lambda i,a:1.02-.05*crease(i*.62+.5*sin(a+1))*(.4+.6*smooth(.35,.5,i/20)),dark=lambda t,a:.35*(1-smooth(.18,.42,t))+.25*crease(t*12.4+.8*sin(a+1))+.12*crease(1.5*a+3*t))
        low=a+fu*.2;fwd=unit(np.cross(fu,np.cross(foot,fu)))   # knee piece and shin plate before, the hose shows behind
        front=lambda i,a:'greave' if True else 'hose'
        m.tube('hose',[lerp(k,low,t) for t in (.5,.7,.85,1.)],[1.95,1.8,1.65,1.6],18,dark=lambda t,a:.2*crease(1.5*a+2*t)+.25*smooth(.7,1,t))
        G_=[(-.13,1.7,.2),(-.08,2.35,.5),(.02,2.55,.6),(.12,2.35,.5),(.16,2.05,.45),(.3,2.1,.5),(.5,2.05,.45),(.75,1.8,.4),(.95,1.75,.35)]
        m.tube('greave',[lerp(k,low,t)+fwd*o for t,x,o in G_],[(x*.88,x*1.10) for t,x,o in G_],20,up=fwd,dark=lambda t,a:.6*max(0,1-abs(t-.42)/.10)+.45*smooth(.45,.8,t)-.25*max(0,1-abs(t-.25)/.15)+.45*smooth(.35,.95,abs(cos(a)))+.12*crease(t*9))
        fz=unit(np.cross(np.cross(foot,fu),foot));side=np.cross(foot,fz);heel=a-foot*2.2-fz*1.4
        F_=[(-.1,.9,.9,.2),(.7,1.4,1.6,.6),(2.4,1.45,1.8,.8),(4.8,1.5,1.35,.3),(7.4,1.3,.85,-.15),(9.6,.8,.5,-.25),(11.4,.3,.3,-.2)]
        m.loft('boot',[(heel+foot*y+fz*(z+1.1),side*w_,fz*hh) for y,w_,hh,z in F_],16,dark=lambda t,a:.3*(1-smooth(0,.5,t))-.1*t+.2*abs(cos(a))**3)
        m.loft('sole',[(heel+foot*y+fz*(-.2),side*(w_+.1),fz*.4) for y,w_,hh,z in F_],16)
    # Skirt: pleated all round, wider below
    th=[lerp(J['hi'+s],J['kn'+s],HEM+.05) for s in 'LR'];hy=np.cross(-down,px)
    fr=max([(p-hc).dot(hy) for p in th]+[.8])+3.6;bk=max([-(p-hc).dot(hy) for p in th]+[.8])+3.4
    fold=lambda i,a:1.03-(.012+.018*i)*(crease(6*a)+.5*crease(3.5*a+1.9))
    e=HEM*14.5/H
    S=[(.24,4.6,3.9),(.10,5.2,4.3),(-e*.45,5.7,4.7),(-e,6.0,4.9)]
    S=[tuple(lerp(a,b,curl) for a,b in zip(p,q)) for p,q in zip(S,[(.24,4.9,4.2),(.10,5.8,5.4),(-.10,5.7,5.7),(-.26,4.8,4.6)])]
    R=[]
    for i,(t,w,d) in enumerate(S):
        u=(i/3)**1.4*(1-curl)**.5;dd=max(d,lerp(d,(fr+bk)/2,u));R.append(ring(t,w,dd,(fr-bk)/2*u,0 if t<.2 else None))
    p,x,y=R[-1];R=straight(R,3);pleat=lambda a:crease(6*a)+.45*crease(12*a+.6)
    m.loft('skirt',R,72,shape=lambda i,a:fold(i/3,a),dark=lambda t,a:.35*(1-smooth(0,.25,t))+.42*pleat(a)*(.5+.5*t)-.06+.25*smooth(.9,1,t))
    if curl>.5: m.loft('skirt',[(p-down*.6+down*3.6*sin(t),x*max(cos(t),.05),y*max(cos(t),.05)) for t in np.linspace(0,1.55,9)],56,shape=lambda i,a:fold(3,a),dark=lambda t,a:.12*pleat(a))   # bent double: the seat, round under the cloth
    for s in 'LR':   # over a lifted thigh the skirt lies on it
        h,k=J['hi'+s],J['kn'+s];t=unit(k-h);g=1-smooth(.80,.985,t.dot(down))
        if g>.02:
            e=HEM+.02;fo=lambda i,a:1.02-.05*(crease(2.5*a+i*.2)+.7*crease(1.5*a+1.9))
            m.tube('skirt',[h-t*1.2,h+t*1.,lerp(h,k,e*.6),lerp(h,k,e)],[(3.1,3.3),(3.5,3.7),(3.6,3.8),(3.6,3.8)],24,shape=fo,dark=lambda t_,a:.3*crease(3*a+.3)+.2*smooth(.85,1,t_))
    # Quilted coat and its belt
    body=straight([ring(.22,4.5,3.8,-.2),ring(.36,4.45,3.8,-.2),ring(.55,4.9,4.2,-.2),ring(.8,5.3,4.3,-.2),ring(1.,4.6,3.6,-.2)],4)
    m.loft('tunic',body,48,shape=lambda i,a:1.02-.03*pleat(a),dark=lambda t,a:.30*pleat(a)*(1 if t<.8 else .6)+.10*crease(t*7+.7*sin(a))+.35*max(0,1-abs(t-.1)/.18)-.04)
    m.loft('belt',[ring(.225,4.7,4.05,-.2),ring(.25,4.9,4.25,-.2),ring(.32,4.85,4.25,-.2),ring(.345,4.6,4.,-.2)],32,paint=lambda i,a:'belt' if sin(a)>-.1 else 'beltb')
    b=ring(.285,1,1,-.2);ax=(b[1],b[2],bz);
    for q in (-1,1):   # a round boss hangs at either hip
        c=ring(.12,1,1,0,0);p=c[0]+c[1]*q*5.6+c[2]*1.0;ax_=(c[2],-down,c[1]*q);m.oval('plate',p,ax_,(2.2,2.3,.95),16,6);m.line=.1;m.oval('stud',p+c[1]*q*.85,ax_,(.8,.8,.45),10,4);m.line=.55
    m.ref=(-bz,unit(cx-bz*cx.dot(bz)));arms={s:unit(J['el'+s]-J['sh'+s]) for s in 'LR'}
    # The mantle of the hood: from the neck out over the shoulders, lower in the middle before and behind; it lifts with a raised arm
    cy=unit(np.cross(bz,cx));mf=lambda i,a:crease(2*a+i*.12)+.7*crease(3*a-i*.16+1.1)
    C_=[(sc-bz*2.7-cy*.2,cx*(MW+.1),cy*4.75),(sc-bz*1.5-cy*.2,cx*(MW+.2),cy*4.7),(sc+bz*.6-cy*.2,cx*(MW-.1),cy*4.5),(sc+bz*2.0-cy*.1,cx*(MW-1.7),cy*4.0),(sc+bz*2.7,cx*3.6,cy*3.3),(sc+bz*3.7+cy*.2,cx*2.7,cy*2.8)]
    C_=straight(C_,4)
    def drop(i,a):
        g=1-smooth(0,14,i);s=abs(cos(a));o=bz*g*(.9*s**1.5-(1.3 if sin(a)>0 else .9)*(1-s)**1.5+.14*sin(3*a+1)+.1*sin(7*a))
        arm=arms['R' if cos(a)>0 else 'L'];return o+bz*3.0*max(arm.dot(bz)+.15,0)*s**2*g+0*cy
    m.loft('hood',C_,56,shape=lambda i,a:1.02-.022*mf(i,a),dark=lambda t,a:.22*mf(t*20,a)+.35*(1-smooth(0,.14,t))-.1*smooth(.2,.5,t)+.25*smooth(.72,1,t),move=drop)
    # Arms: a short puffed dark sleeve edged with a brown strap, the light sleeve below it, brown cuff, bare hand
    sp=None
    if 'bow0' in J: u=unit(J['bow2']-J['bow0']);sp=(J['bow0']-u*.8,J['bow2']+u*3.4)   # as long as the original's, its dark ends included
    for s,q in (('L',-1),('R',1)):
        sh,el,wr,ha=J['sh'+s],J['el'+s],J['wr'+s],J['ha'+s];ud=arms[s]
        m.at['up'+s]=len(m.v)
        C=curve([sh-cx*q*2.2+bz*.4,sh-cx*q*.5-bz*.4,lerp(sh,el,.3),lerp(sh,el,.65),lerp(sh,el,.92)],3);cr_=np.interp(np.linspace(0,1,len(C)),[0,.25,.5,.75,1],[1.5,2.1,2.5,2.35,2.1])
        fr_=unit(np.cross(cx,ud)) if abs(cx.dot(ud))<.9 else cy
        if fr_.dot(cy)<0 and abs(fr_.dot(cy))>.3: fr_=-fr_
        m.tube('mail',C,cr_,20,dark=lambda t,a:.2*crease(t*5+.4*sin(a)))
        m.tube('arm',[lerp(sh,el,t)+(fr_*.45+cx*q*.35)*w_ for t,w_ in ((.06,.8),(.12,1),(.3,1),(.48,1),(.52,1),(.68,1),(.74,.8))],[1.9,2.4,2.5,2.35,2.45,2.25,1.8],18,dark=lambda t,a:.5*max(0,1-abs(t-.56)/.08)+.2*smooth(.8,1,t))
        m.oval('plate',el-unit(unit(wr-el)-ud)*.5,(m.frame(ud),np.cross(ud,m.frame(ud)),ud),(2.25,2.25,1.7),14,6)
        q2=curve([lerp(sh,el,.85),el,lerp(el,wr,.4),lerp(el,wr,.9)],4);m.at['lo'+s]=len(m.v)
        m.tube('sleeve',q2,list(np.interp(np.linspace(0,1,len(q2)),[0,.5,1],[2.0,2.0,1.65])),18,shape=lambda i,a:1-.05*crease(i*.8+.4*sin(a)),dark=lambda t,a:.25*(1-smooth(.2,.5,t))+.18*crease(t*5+.4*sin(a)))
        d0=unit(wr-el);m.tube('plate',[lerp(el,wr,.86),lerp(el,wr,.9),wr+d0*.4],[1.5,1.85,1.65],16,dark=lambda t,a:.15)
        m.at['ha'+s]=len(m.v)
        d=unit(lerp(d0,unit(ha-wr),.6));pc=wr+d*1.7;grip=False
        if sp:
            u=unit(sp[1]-sp[0]);w=ha-sp[0];l=w.dot(u);n=w-u*l;grip=np.linalg.norm(n)<3.2 and 0<l<np.linalg.norm(sp[1]-sp[0])
        if grip:   # a fist round the shaft
            c=sp[0]+u*l;d=unit(c-wr);n=unit(np.cross(d,u));dd=np.cross(u,n);m.line=.35
            m.tube('hand',[wr,lerp(wr,c,.5)],[1.4,1.5],10);m.oval('hand',c,(n,dd,u),(1.25,1.25,1.5),12,6)
            for i in range(4): e=c+u*(1.15-.77*i);m.tube('hand',[e+dd*1.05*cos(t)+n*1.3*sin(t) for t in (-1.9,-.9,0,.9,1.9)],.54,8)
            m.line=.55
        else:
            sd=unit(cx*q-d*d.dot(cx*q));f=np.cross(sd,d)*q;m.line=.35
            m.oval('hand',pc,(f,sd,d),(1.6,1.05,1.65),12,6)
            for i in range(4): o=pc+f*(.95-.62*i)+d*1.;e=o+d*(1.7-.2*abs(i-1.3))-sd*(.8+.1*i);m.tube('hand',[o,lerp(o,e,.55)+sd*.1,e],[.68,.64,.52],8)
            o=pc+f*1.1-d*.2;m.tube('hand',[o,o+f*.8+d*.6,o+f*.9+d*1.5],[.85,.75,.55],8);m.line=.55
    m.at['head']=len(m.v)
    # Head: a face in a mail hood, shaded by the wide brim of an iron hat
    m.ref=(bz,m.ref[1]);hd=J['head'];f=unit(J['hdf']-hd);hz=unit(J['hdu']-hd);hx=unit(np.cross(f,hz));hz=np.cross(hx,f);at=lambda i,j,k:hd+hx*i+f*(j+HY)+hz*(k+HZ);ax=(hx,f,hz)
    m.line=.2;nb=sc+bz*3.0
    m.tube('hood',[nb,lerp(nb,at(0,-.5,-2),.55),at(0,-.4,-2.0)],[3.2,2.9,2.9],18,dark=lambda t,a:.15+.1*crease(3*a))
    m.loft('hood',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((.3,-4.4,1.5,1.5),(.1,-3.5,2.5,2.5),(-.3,-1.8,2.95,2.95),(-.5,.2,2.95,2.95),(-.5,1.6,2.7,2.8))],22,dark=lambda t,a:.12*crease(2.5*a+t*4)+.1*smooth(.6,1,t))
    m.loft('skin',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((1.25,-2.9,.7,.9),(1.1,-2.2,1.35,2.),(.95,-.9,1.8,2.35),(.9,.5,2.1,2.35),(.8,1.9,2.,2.1))],18,dark=lambda t,a:.35*smooth(.6,1.,t)+.2*smooth(.4,1,abs(cos(a))))
    m.loft('skin',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((2.8,.6,.3,.4),(3.1,-.3,.42,.5),(3.2,-.9,.6,.6),(2.7,-1.3,.5,.4))],10)
    m.loft('hood',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((.75,-3.7,1.5,1.7),(.75,-2.9,2.35,2.35),(.55,-1.4,2.75,2.45),(.4,.2,2.8,2.4),(.3,1.2,2.6,2.2))],22,dark=lambda t,a:.35*smooth(.3,.95,abs(cos(a)))+.1*crease(2.5*a+t*4))   # its edge leaves only a narrow face
    for q in (-1,1): m.oval('eye',at(q*.85,2.75,.75),ax,(.42,.35,.28),8,4)
    m.line=.4;tf,tz=f*cos(TILT)+hz*sin(TILT),hz*cos(TILT)-f*sin(TILT);o_=at(0,-.35,1.)
    m.loft('helm',straight([(o_+tz*(k-1)+tf*y,hx*r_,tf*r_*1.05) for r_,k,y in ((2.85,.95,0),(3.15,1.05,0),(3.25,1.7,0),(3.15,2.6,0),(2.8,3.4,-.05),(2.1,4.1,-.1),(1.05,4.55,-.15),(.1,4.68,-.15))],2),30,dark=lambda t,a:.45*(1-smooth(.05,.2,t))+.75*smooth(.3,.95,abs(cos(a)))*(1-smooth(.6,1.,t))+.12*crease(1.5*a),move=lambda i,a:tz*(1-smooth(0,5,i))*(.75*smooth(.3,.9,sin(a))-1.0*smooth(.2,-.5,sin(a))))
    m.at['rest']=len(m.v);m.line=.4
    m.head_frame = at(0,0,0),hx,f,hz
    if not sp: return m
    a,b=sp;u=unit(b-a);L=np.linalg.norm(b-a);T=np.linspace(0,NECK_,41)
    w=unit(np.cross(u,cx if abs(u.dot(cx))<.8 else cy))
    if 'axe' in J: w=J['axe']-J['bow1'];w=unit(w-u*w.dot(u))
    v=np.cross(u,w);P=lambda t:lerp(a,b,t)
    if hasattr(m,'polearm'):
        m.polearm(a,b,w,v)
        return m
    m.line=.3;m.tube('staff',[P(t) for t in T],[THIN+.04*sin(t*23)+.03*sin(t*61+1) for t in T],12,length=70)
    m.tube('disc',[P(NECK_)+u*k for k in (-1.5,-1.0,-.3,.3,1.0,1.5)],[.7,1.7,2.45,2.45,1.6,.75],14)
    m.tube('point',[P(t) for t in (NECK_+.01,NECK_+.1,.93,1.)],[.62,.58,.42,.12],8)
    c=P(AXE);m.line=.12
    # the blade: a fan from the shaft, thick in the middle; opposite a short beak
    for sg in (1,-1):
        E_=[c+w*.3+v*sg*.0]
    def slab(pts,th):
        n0=len(m.v);k=len(pts)
        for z_ in (1,-1):
            for i_,(x_,h_) in enumerate(pts): q_=c+w*x_+u*h_+v*z_*(th if x_<4 else th*.35);m.v.append(q_);m.t.append((x_+31,z_*th,h_+9));m.d.append(.25 if x_<1.5 else -.05);m.w.append(m.line)
        for i_ in range(k): j_=(i_+1)%k;m.f.append((n0+i_,n0+j_,n0+k+j_,n0+k+i_));m.m.append('axe')
        for i_ in range(1,k-1): m.f.append((n0,n0+i_,n0+i_+1));m.m.append('axe');m.f.append((n0+k,n0+k+i_+1,n0+k+i_));m.m.append('axe')
    slab([(.2,1.0),(2.6,1.2),(5.0,3.2),(6.1,5.0),(6.6,2.4),(6.6,-2.4),(6.1,-5.0),(5.0,-3.2),(2.6,-1.2),(.2,-1.0)],.5)
    slab([(-.2,.9),(-.2,-.9),(-2.2,-1.3),(-2.9,-1.),(-2.9,.9),(-2.2,1.2)],.4)
    m.line=.4
    return m
HEM,MW,NECK_,AXE,HY,HZ,TILT=.32,7.0,.632,.815,.3,1.75,.32
THIN=.6
HOSE=[2.6,2.35,2.05,1.95,1.6]
def joints(z,job): return {str(n):p.astype(float) for n,p in zip(z['names'],z[job]) if np.isfinite(p).all()}
figure=build=body
