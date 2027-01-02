"""The lancer (Guard B)  in the original's costume, built round the fitted joints (the manner of robin/model.py). x right, y forward, z up; 1 = one original pixel."""
from math import cos,sin,pi,tau,radians
import numpy as np
A=lambda *v:np.array(v,float)
def unit(v): return v/max(np.linalg.norm(v),1e-9)
def lerp(a,b,t): return a+(b-a)*t
# Flat faces round a part. A face, not a corner, looks to the side and to the front.
FACES={'hose':6,'sleeve':6,'boot':6,'bootcuff':6,'cuff':6,'skirt':8,'tunic':8,'puff':8,'hood':8,'belt':8,'strap':6,'hand':4,'sole':4}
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
def body(J,mesh=Mesh):
    m=mesh();m.at={};up=A(0,0,1);J={k:np.asarray(v,float) for k,v in J.items()}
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
        low=a+fu*.2;c=lerp(k,a,BOOT_TOP)
        m.tube('boot',[c,lerp(c,low,.3),lerp(c,low,.62),lerp(c,low,.85),low,a-fu*1.1],[2.1,1.9,1.55,1.5,1.7,1.75],18,dark=lambda t,a:.45*(1-smooth(.6,1.,t))+.3*crease(t*6+.6*sin(a))+.15*crease(1.5*a+2*t))
        m.tube('bootcuff',[lerp(c,low,t) for t in (-.12,-.06,.04,.14,.24,.32,.40)],[2.0,2.45,2.65,2.65,2.55,2.35,1.9],18,shape=lambda i,a:1+.05*sin(3*a+1),dark=lambda t,a:.55*smooth(.55,1,t)-.1+.2*crease(2.5*a))
        fz=unit(np.cross(np.cross(foot,fu),foot));side=np.cross(foot,fz);heel=a-foot*2.2-fz*1.4
        F_=[(-.1,.9,.9,.2),(.7,1.4,1.7,.6),(2.4,1.5,1.9,.8),(4.8,1.6,1.55,.4),(7.4,1.5,1.,-.1),(9.2,1.05,.65,-.2),(10.2,.5,.4,-.2)]
        m.loft('boot',[(heel+foot*y+fz*(z+1.1),side*w_,fz*hh) for y,w_,hh,z in F_],16,dark=lambda t,a:.4*(1-smooth(0,.5,t))-.15*t+.25*abs(cos(a))**3)
        m.loft('sole',[(heel+foot*y+fz*(-.2),side*(w_+.1),fz*.4) for y,w_,hh,z in F_],16)
    m.legs=len(m.f)
    # Skirt: pleated all round, wider below
    th=[lerp(J['hi'+s],J['kn'+s],HEM+.05) for s in 'LR'];hy=np.cross(-down,px)
    fr=max([(p-hc).dot(hy) for p in th]+[.8])+3.6;bk=max([-(p-hc).dot(hy) for p in th]+[.8])+3.4
    fold=lambda i,a:1.03-(.012+.018*i)*(crease(6*a)+.5*crease(3.5*a+1.9))
    e=HEM*14.5/H
    S=[(.24,4.55,3.9),(.10,5.1,4.3),(-e*.45,5.75,4.7),(-e,6.25,5.0)]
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
    m.loft('belt',[ring(.225,4.7,4.05,-.2),ring(.25,4.9,4.25,-.2),ring(.32,4.85,4.25,-.2),ring(.345,4.6,4.,-.2)],32)
    b=ring(.285,1,1,-.2);ax=(b[1],b[2],bz);m.line=.1;m.oval('stud',b[0]+b[2]*4.5,ax,(.8,.35,.6),8,4);m.line=.55
    m.ref=(-bz,unit(cx-bz*cx.dot(bz)));arms={s:unit(J['el'+s]-J['sh'+s]) for s in 'LR'}
    # The mantle of the hood: from the neck out over the shoulders, lower in the middle before and behind; it lifts with a raised arm
    cy=unit(np.cross(bz,cx));mf=lambda i,a:crease(2*a+i*.12)+.7*crease(3*a-i*.16+1.1)
    C_=[(sc-bz*2.7-cy*.2,cx*(MW+.1),cy*4.75),(sc-bz*1.5-cy*.2,cx*(MW+.2),cy*4.7),(sc+bz*.6-cy*.2,cx*(MW-.1),cy*4.5),(sc+bz*2.0-cy*.1,cx*(MW-1.7),cy*4.0),(sc+bz*2.7,cx*3.6,cy*3.3),(sc+bz*3.7+cy*.2,cx*2.7,cy*2.8)]
    C_=straight(C_,4)
    def drop(i,a):
        g=1-smooth(0,14,i);s=abs(cos(a));o=bz*g*(.9*s**1.5-(1.3 if sin(a)>0 else .9)*(1-s)**1.5+.14*sin(3*a+1)+.1*sin(7*a))
        arm=arms['R' if cos(a)>0 else 'L'];return o+bz*3.0*max(arm.dot(bz)+.15,0)*s**2*g+0*cy
    m.mantle=(sc,cx,cy,bz)
    m.loft('cape',C_,56,shape=lambda i,a:1.02-.022*mf(i,a),dark=lambda t,a:.22*mf(t*20,a)+.35*(1-smooth(0,.14,t))-.1*smooth(.2,.5,t)+.25*smooth(.72,1,t),move=drop)
    # Arms: a short puffed dark sleeve edged with a brown strap, the light sleeve below it, brown cuff, bare hand
    sp=(J['bow0'],J['bow2']) if 'bow0' in J else None
    for s,q in (('L',-1),('R',1)):
        sh,el,wr,ha=J['sh'+s],J['el'+s],J['wr'+s],J['ha'+s];ud=arms[s]
        m.at['up'+s]=len(m.v)
        C=curve([sh-cx*q*2.2+bz*.4,sh-cx*q*.5-bz*.5,lerp(sh,el,.22),lerp(sh,el,.45),lerp(sh,el,.60)],3);cr_=np.interp(np.linspace(0,1,len(C)),[0,.25,.5,.75,1],[1.5,1.95,2.6,2.8,2.6])
        m.tube('puff',C,cr_,24,shape=lambda i,a:1.02-.05*crease(3*a+i*.08)*smooth(2,6,i),dark=lambda t,a:.30*crease(3*a+1)*smooth(.2,.5,t)+.1*(1-t))
        m.tube('strap',[lerp(sh,el,t) for t in (.56,.60,.68,.72)],[2.4,2.72,2.68,2.2],18,dark=lambda t,a:.2*crease(3*a))
        q2=curve([lerp(sh,el,.6),lerp(sh,el,.85),el,lerp(el,wr,.35),lerp(el,wr,.72)],4);m.at['lo'+s]=len(m.v)
        m.tube('sleeve',q2,list(np.interp(np.linspace(0,1,len(q2)),[0,.5,1],[2.05,2.0,1.75])),18,shape=lambda i,a:1-.05*crease(i*.8+.4*sin(a)),dark=lambda t,a:.35*(1-smooth(0,.3,t))+.18*crease(t*5+.4*sin(a)))
        d0=unit(wr-el);m.tube('cuff',[lerp(el,wr,.60),lerp(el,wr,.66),lerp(el,wr,.85),wr+d0*.3],[1.7,1.92,1.85,1.65],16,dark=lambda t,a:.15*crease(t*3+a))
        m.at['ha'+s]=len(m.v)
        d=unit(lerp(d0,unit(ha-wr),.6));pc=wr+d*1.4;grip=False
        if sp:
            u=unit(sp[1]-sp[0]);w=ha-sp[0];l=w.dot(u);n=w-u*l;grip=np.linalg.norm(n)<3.2 and 0<l<np.linalg.norm(sp[1]-sp[0])
        if grip:   # a fist round the shaft
            c=sp[0]+u*l;d=unit(c-wr);n=unit(np.cross(d,u));dd=np.cross(u,n);m.line=.35
            m.tube('hand',[wr,lerp(wr,c,.5)],[1.14,1.16],10);m.oval('hand',c,(n,dd,u),(1.12,1.12,1.34),12,6)
            for i in range(4): e=c+u*(1.02-.68*i);m.tube('hand',[e+dd*.98*cos(t)+n*1.13*sin(t) for t in (-1.9,-.9,0,.9,1.9)],.42,8)
            m.line=.55
        else:
            sd=unit(cx*q-d*d.dot(cx*q));f=np.cross(sd,d)*q;m.line=.35
            m.oval('hand',pc,(f,sd,d),(1.28,.82,1.4),12,6)
            for i in range(4): o=pc+f*(.77-.51*i)+d*.83;e=o+d*(1.38-.18*abs(i-1.3))-sd*(.62+.08*i);m.tube('hand',[o,lerp(o,e,.55)+sd*.1,e],[.48,.44,.36],8)
            o=pc+f*.92-d*.2;m.tube('hand',[o,o+f*.6+d*.46,o+f*.7+d*1.2],[.61,.52,.41],8);m.line=.55
    m.at['head']=len(m.v)
    # Head: a face in a mail hood, shaded by the wide brim of an iron hat
    m.ref=(bz,m.ref[1]);hd=J['head'];f=unit(J['hdf']-hd);hz=unit(J['hdu']-hd);hx=unit(np.cross(f,hz));hz=np.cross(hx,f);at=lambda i,j,k:hd+hx*i+f*(j+HY)+hz*(k+HZ);ax=(hx,f,hz)
    m.face=(at,ax)
    m.line=.2;nb=sc+bz*3.2
    m.tube('hood',[nb,lerp(nb,at(0,-.6,-2),.55),at(0,-.5,-2.2)],[2.9,2.7,2.8],18,dark=lambda t,a:.35+.1*crease(3*a))
    m.loft('hood',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((.1,-4.2,1.3,1.4),(-.1,-3.4,2.3,2.4),(-.4,-1.8,2.75,2.75),(-.6,0.,2.8,2.8),(-.6,1.6,2.6,2.7))],22,dark=lambda t,a:.15*crease(2.5*a+t*4)+.25*smooth(.6,1,t))
    m.loft('skin',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((1.1,-3.1,.9,1.),(.95,-2.4,1.55,1.9),(.7,-1.,1.95,2.5),(.6,.6,1.95,2.5),(.5,1.7,1.7,2.2))],18,dark=lambda t,a:.45*smooth(.5,.95,t)+.15*smooth(.4,1,abs(cos(a))))
    m.loft('skin',[(at(0,j,k),hx*w,f*d) for j,k,w,d in ((2.9,.7,.3,.4),(3.3,-.3,.42,.5),(3.4,-.9,.62,.6),(2.9,-1.3,.5,.4))],10)
    for q in (-1,1): m.oval('eye',at(q*.85,2.92,.04),ax,(.42,.35,.28),8,4)
    m.line=.3;tf,tz=f*cos(TILT)+hz*sin(TILT),hz*cos(TILT)-f*sin(TILT);o_=at(0,-.35,1.);Tn=lambda r,k:(o_+tz*(k-1),hx*r,tf*r*.86)
    hat=lambda rs:[Tn(r,k) for r,k in rs]
    # Kettle hat with a rolled brass edge and a recessed underside
    m.loft('helm',straight(hat(((2.9,.94),(3.6,.92),(4.6,.87),(BR-.5,.71),(BR,.62),(BR,.98))),2),40,closed=False,
        dark=lambda t,a:.15*(1-smooth(0,.25,t))+.5*smooth(.5,.95,abs(cos(a)))*smooth(.35,.8,t)+.2*smooth(.86,.97,t)-.12+.08*crease(2.5*a+3*t))
    m.loft('brim',straight(hat(((BR,.98),(BR-.35,1.08),(4.95,1.19),(3.72,1.48))),2),40,closed=False,dark=lambda t,a:.35)
    m.loft('helm',straight(hat(((3.8,1.34),(3.5,2.6),(2.95,3.5),(2.3,4.2),(1.1,4.55),(.15,4.65))),2),32,
        dark=lambda t,a:.5*smooth(.35,.95,abs(cos(a)))*(1-smooth(.6,1,t))-.06+.10*crease(2.5*a+3*t))
    m.at['rest']=len(m.v);m.line=.4
    if not sp: return m
    a,b=sp;u=unit(b-a);L=np.linalg.norm(b-a);T=np.linspace(0,NECK_,41)
    m.line=.3;m.tube('staff',[lerp(a,b,t) for t in T],[THIN+.05*sin(t*23)+.04*sin(t*61+1) for t in T],12,length=70)
    w=unit(np.cross(u,cx if abs(u.dot(cx))<.8 else cy));v=np.cross(u,w)
    m.tube('steel',[lerp(a,b,t) for t in (NECK_-.01,NECK_+.01,NECK_+.035,NECK_+.06,NECK_+.085)],[.7,.85,1.0,.85,.55],10)
    m.tube('point',[lerp(a,b,t) for t in (NECK_+.075,NECK_+.12,.97,1.)],[.62,.52,.36,.12],8)
    c=lerp(a,b,NECK_+.005);m.tube('wing',[c-w*2.3+u*.35,c-w*1.,c+w*1.,c+w*2.3+u*.35],[.3,.6,.6,.3],8)
    return m
BOOT_TOP,HEM,MW,BR,NECK_,HY,HZ,TILT=.36,.57,6.95,5.9,.775,.55,1.1,.14
THIN=.6
HOSE=[2.6,2.35,2.05,1.95,1.6]
def joints(z,job): return {str(n):p.astype(float) for n,p in zip(z['names'],z[job]) if np.isfinite(p).all()}
figure=build=body
