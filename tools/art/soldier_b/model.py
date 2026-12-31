"""The knight with the two-handed sword (Soldier B00-B05), built round the fitted joints as soldier_a/model.py. x right, y forward, z up; 1 = one original pixel.
One geometry for all six; palette.py holds the colours of each. m.at marks the parts for people/arms.py and headfix.py."""
from math import cos,sin,pi,tau,radians
import numpy as np
A=lambda *v:np.array(v,float)
def unit(v): return v/max(np.linalg.norm(v),1e-9)
def lerp(a,b,t): return a+(b-a)*t
# Flat faces round a part. A face, not a corner, looks to the side and to the front.
FACES={'plate':8,'leg':6,'vamb':6,'boot':6,'helm':8,'coat':8,'bib':8,'hem':8,'belt':8,'scab':4,'grip':4,'guard':4,'hand':4}
def flat(n,a): return 1.03*(1+.35/n)*cos(pi/n)**.6/cos((a+pi/n)%(tau/n)-pi/n)
class Mesh:
    def __init__(s): s.v=[];s.f=[];s.m=[];s.t=[];s.d=[];s.w=[];s.k=0;s.line=.45   # d: painted shade, 0..1; w: width of the dark outline; line: the width in use
    def loft(s,mat,rings,sides=20,closed=True,shape=None,dark=None,length=None,base=None):
        n0=len(s.v);s.k+=1;far=0;o=s.k*17.3;F=FACES.get(base or ('tab' if callable(mat) else mat))
        if F: sides=2*F*max(1,round(sides/(2*F)))
        for i,(p,x,y) in enumerate(rings):
            rr=max(np.linalg.norm(x),np.linalg.norm(y));far+=np.linalg.norm(p-rings[i-1][0]) if i else 0
            for j in range(sides):
                a=tau*j/sides;k=(shape(i,a) if shape else 1)*(flat(F,a) if F else 1)
                s.v.append(p+x*cos(a)*k+y*sin(a)*k);s.t.append((cos(a),sin(a),far) if mat in ("mail","bib") else (o+rr*cos(a),rr*sin(a),far if length is None else length*i/(len(rings)-1)));s.d.append(dark(i/(len(rings)-1),a) if dark else 0.);s.w.append(s.line)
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
def crease(v): return (1-abs(sin(v)))**3   # a narrow valley at every multiple of pi
def smooth(a,b,x): x=min(max((x-a)/(b-a),0),1);return x*x*(3-2*x)
def build(J, mesh_type=Mesh):
    m=mesh_type();m.at={};up=A(0,0,1);hips,sh=J['pelvis'],J['chest'];px=unit(J['hiR']-J['hiL']);cx=unit(J['shR']-J['shL']);H=np.linalg.norm(sh-hips);sp=unit(sh-hips)
    be=J['be'] if 'be' in J else (hips+sh)/2
    ax=lambda t:hips*(1-t)*(1-2*t)+4*be*t*(1-t)+sh*t*(2*t-1);tn=lambda t:unit(hips*(4*t-3)+be*(4-8*t)+sh*(4*t-1))
    def ring(t,w,d,off=0):
        z=tn(min(max(t,0),1));x=unit(lerp(px,cx,min(max(t,0),1)));y=unit(np.cross(z,x));x=np.cross(y,z);c=ax(min(t,1))+(z*(t-1)*H if t>1 else 0);return (c+y*off,x*w,y*d)
    m.ref=(-sp,unit(px-sp*px.dot(sp)))
    # ---- legs: cuisse, poleyn with its wing, greave, pointed sabaton
    m.line=.4
    for s,q in (('L',-1),('R',1)):
        h,k,a,t=J['hi'+s],J['kn'+s],J['an'+s].copy(),J['to'+s].copy();shin=unit(k-a)
        fu=up if a[2]<5 and abs(unit(t-a)[2])<.6 else unit(np.cross(np.cross(t-a,shin),t-a));v=t-a;foot=unit(v-fu*v.dot(fu)*.3);a=a+fu*.6
        kd=unit(k-lerp(h,a,.5)+np.cross(sp,px)*.5);th=unit(k-h);b=unit(th+unit(a-k))
        m.tube('leg',[lerp(h,k,.0),lerp(h,k,.3),lerp(h,k,.6),lerp(h,k,.86)],[2.9,2.85,2.5,2.25],18)
        m.tube('leg',[lerp(h,k,.8),lerp(h,k,.96),lerp(k,a,.05),lerp(k,a,.16)],[2.05,2.05,1.95,1.9],18,dark=lambda t,a:.22)
        m.tube('leg',[lerp(k,a,.13),lerp(k,a,.2),lerp(k,a,.38),lerp(k,a,.6),lerp(k,a,.8),lerp(k,a,.94)],[2.05,2.2,2.25,1.95,1.55,1.55],18,dark=lambda t,a:.1*crease(a+pi/2)*0)
        kd=unit(kd-b*kd.dot(b));kx=np.cross(kd,b)
        m.oval('leg',k+kd*.75,(kx,kd,-b),(2.0,1.85,2.2),12,6)                                             # poleyn
        m.oval('leg',k+kx*(1.75 if kx.dot(px)*q>0 else -1.75)-kd*.2,(kx,kd,-b),(.55,1.6,1.7),8,4)            # its wing, outside
        fz=unit(np.cross(np.cross(foot,fu),foot));side=np.cross(foot,fz);heel=a-foot*1.8-fz*1.2
        L=[(-.3,.9,.9,.3),(.4,1.5,1.7,.5),(2.,1.7,2.0,.8),(3.4,1.75,1.7,.45),(3.5,1.9,1.75,.45),(5.4,1.85,1.3,.1),(5.5,1.95,1.35,.1),(7.6,1.75,1.0,-.15),(9.2,1.3,.75,-.3),(10.3,.6,.45,-.4)]
        m.loft('boot',[(heel+foot*y*1.08+fz*(z+.5),side*w,fz*hh) for y,w,hh,z in L],12,dark=lambda t,a:.0)
    # ---- skirt of the coat: from the waist round both thighs (the hull of two circles), gold hem
    m.line=.45;S=96;rows=[];dz=unit(lerp(-sp,-up,.35))
    fo=lambda f,a:1.-.05*f*(.6*crease(8*a+.4)+.6*crease(5*a+1.3))
    for t,w,d in ((.58,5.3,3.9),(.5,5.5,4.15),(.4,5.8,4.55),(.28,6.,4.7),(.14,6.15,4.8),(.0,6.3,4.85)):
        c,x,y=ring(t,w,d,.1);rows.append([c+(x*cos(a)+y*sin(a))*flat(8,a)*fo((.58-t)*1.3,a) for a in (tau*j/S for j in range(S))])
    th=lambda s,f:lerp(J['hi'+s],J['kn'+s],f)
    for f,rad in ((.16,4.0),(.54,4.57),(.69,4.89),(.76,5.0)):
        d=unit(sum(unit(J['kn'+s]-J['hi'+s]) for s in 'LR')+dz*1.2);x=unit(px-d*px.dot(d));y=unit(np.cross(x,d));cs=[th(s,f) for s in 'LR'];row=[]
        for j in range(S):
            a=tau*j/S;D=x*cos(a)+y*sin(a);w=1/(1+np.exp(np.clip((cs[0]-cs[1]).dot(D)/.7,-30,30)));row.append(lerp(cs[0],cs[1],w)+D*rad*flat(8,a)*fo(1,a)*(1-.1*abs(sin(a))**2*(1-abs(w-.5)*2)))
        rows.append(row)
    n0=len(m.v);far=0;R=len(rows)
    for i,row in enumerate(rows):
        far+=np.linalg.norm(np.mean(row,0)-np.mean(rows[i-1],0)) if i else 0
        for j,p in enumerate(row): a=tau*j/S;m.v.append(p);m.t.append((60+6.5*cos(a),5*sin(a),far));m.d.append(.22*min(1,i/5)*(.6*crease(8*a+.4)+.6*crease(5*a+1.3))*(i<R-2)+(.25 if i<1 else 0));m.w.append(.45)
    for i in range(1,R):
        for j in range(S): b=n0+i*S;l,r=b+j,b+(j+1)%S;m.f.append((l-S,l,r,r-S));m.m.append('hem' if i==R-1 else 'coat')
    c=len(m.v);m.v.append(np.mean(m.v[n0+(R-3)*S:n0+(R-2)*S],0));m.t.append((60,0,far));m.d.append(.7);m.w.append(.45)
    for j in range(S): m.f.append((n0+(R-1)*S+(j+1)%S,n0+(R-1)*S+j,c));m.m.append('coat')
    # ---- breastplate, over it the coat's collar: a round bib before, a level band behind
    P=[(.40,5.95,4.75,.3),(.42,6.15,4.95,.3),(.52,6.0,4.75,.45),(.62,6.2,5.0,.55),(.74,7.1,5.6,.5),(.86,7.8,5.7,.2),(1.0,8.3,4.9,-.3),(1.10,7.8,4.3,-.5),(1.19,6.2,3.5,-.5),(1.26,3.9,2.9,-.4),(1.30,2.5,2.5,-.3)];ts=[p[0] for p in P];rg=lambda t:ring(t,*[float(np.interp(t,ts,[p[i] for p in P])) for i in(1,2,3)])
    n0=len(m.v);lo,hi=6,7;far=0
    edge=lambda a:(.965+.11*abs(cos(a))**1.6) if sin(a)>0 else (1.075-.03*abs(cos(a))**4)
    base=lambda a:.50-.09*max(0.,min(1.,.35-1.5*sin(a)))   # the back plate reaches lower than the breastplate
    for i in range(lo+hi+1):
        for j in range(S):
            a=tau*j/S;e=edge(a);t=lerp(base(a),e,(i/lo)) if i<=lo else lerp(e,1.30,(i-lo)/hi)
            if i==1: t=base(a)+.02
            c,x,y=rg(t);k=flat(8,a)*(1+(.035 if i>lo else 0));keel=.35*max(0,sin(a))**12*(t<1);p=c+(x*cos(a)+y*sin(a))*k+unit(y)*keel;m.v.append(p);m.t.append((cos(a),sin(a),(i-lo)*.81) if i>=lo else (90+7*cos(a),5*sin(a),t*H));m.w.append(.45)
            m.d.append((.3 if i==0 else .22 if i==lo else 0)+(.10*crease(3*a+.6) if i>lo else .22*max(0.,-sin(a))))
    for i in range(1,lo+hi+1):
        for j in range(S): b=n0+i*S;l,r=b+j,b+(j+1)%S;m.f.append((l-S,r-S,r,l));m.m.append('collar' if i>lo else 'coat')
    # Follow the same chest profile and centre ridge as the surcoat.
    def breast(t,a):
        c,x,y=rg(t)
        return c+(x*cos(a)+y*sin(a))*flat(8,a)+unit(y)*(.35*sin(a)**12+.12)
    m.breast=breast
    # ---- the belt, slung from the right waist to the left hip, and the dagger on it
    q=[]
    for e,w in ((-.03,1.0),(-.024,1.04),(.024,1.04),(.03,1.0)): c,x,y=ring(.33+e,6.2,4.95,.1);q.append((c,(x+unit(sp)*H*.115)*w,y*w))
    m.loft('belt',q,32);bl=ring(.36,1,1,.1);a=bl[0]-bl[1]*6.5;d=unit(-sp*.9+unit(-up)*.5-bl[2]*.25-bl[1]*.12);sx=unit(bl[2]-d*bl[2].dot(d));sy=np.cross(d,sx)
    m.loft('scab',[(a+d*l,sx*w,sy*t) for l,w,t in ((-2.6,.5,.5),(-1.,.55,.5),(-.9,1.2,.6),(0,1.2,.6),(.1,1.,.6),(6.,.75,.5),(8.2,.2,.2))],8)
    # ---- arms: pauldron, plates, couter, gauntlet
    m.ref=(-sp,unit(cx-sp*cx.dot(sp)))
    cy=unit(np.cross(sp,cx));m.line=.45
    for s,q in (('L',-1),('R',1)):                              # pauldrons: a dome and two lames, half turned with the arm
        a,e=J['sh'+s],J['el'+s];ad=unit(e-a);zz=unit(-sp*.75+cx*q*.35+ad*.75);o=a+ad*.8+cx*q*1.15-cy*.5+sp*.2;x=unit(cx-zz*cx.dot(zz));y=np.cross(zz,x)
        m.loft('paul',[(o+zz*l,x*w,y*d) for l,w,d in ((-2.9,.8,.9),(-2.7,2.0,2.3),(-2.0,2.75,3.15),(-.9,3.1,3.55),(.4,3.2,3.7),(1.2,3.2,3.65),(1.5,3.35,3.8),(1.7,2.9,3.35))],24,dark=lambda t,a:.35*smooth(.93,1,t))
        m.loft('paul',[(o+zz*l,x*w,y*d) for l,w,d in ((.9,3.0,3.2),(2.5,3.05,3.25),(2.8,3.15,3.35),(3.,2.7,2.9),(3.9,2.7,2.85),(4.1,2.2,2.4))],20)
    m.line=.38
    for s,q in (('L',-1),('R',1)):
        a,e,w,h=J['sh'+s],J['el'+s],J['wr'+s],J['ha'+s];fd=unit(w-e);m.at['up'+s]=len(m.v)
        m.tube('mail',[lerp(a,e,.1),lerp(a,e,.5),lerp(a,e,.9),e],[2.35,2.3,2.2,2.05],14)
        m.at['lo'+s]=len(m.v)
        ed=unit(e-lerp(a,w,.5)+cx*q*.01);z=unit(w-a);ed=unit(ed-z*ed.dot(z));m.oval('vamb',e+ed*.35,(np.cross(ed,z),ed,z),(2.25,2.05,2.3),12,6)
        m.tube('vamb',[lerp(e,w,.12),lerp(e,w,.35),lerp(e,w,.62)],[2.1,2.1,1.8],14)
        m.tube('vamb',[lerp(e,w,.56),lerp(e,w,.6),lerp(e,w,.95),w],[2.3,2.35,1.85,1.7],14)       # the gauntlet's cuff
        m.at['ha'+s]=len(m.v)
        d=unit(lerp(fd,unit(h-w),.5));sd=unit(cx*q-d*d.dot(cx*q));f=np.cross(sd,d)*q;pc=w+d*1.2
        m.oval('hand',pc,(f,sd,d),(1.7,1.3,1.9),10,5)
        for i in range(4): o=pc+f*(.98-.64*i)+d*.9;m.tube('hand',[o-sd*.1,o+d*.95-sd*.6,o+d*.2-sd*1.6],[.66,.68,.55],8)
        o=pc+f*1.-d*.3;m.tube('hand',[o,o+f*.6+d*.7,o+f*.5+d*1.6-sd*.7],[.8,.74,.55],8)
    # ---- great helm
    c=J['head'];f=unit(J['face']);hz=J['hdu']-c if 'hdu' in J else unit(c-sh);hz=unit(hz-f*hz.dot(f));hx=np.cross(f,hz);at=lambda i,j,k:c+hx*i+f*(j-.15)+hz*k;m.at['head']=len(m.v)
    m.tube('bib',[at(0,-.2,-6.4),at(0,-.3,-4.9),at(0,-.3,-3.)],[(2.5,2.7),(2.25,2.5),(2.1,2.4)],16,up=f,dark=lambda t,a:.35)
    m.head_frame = (at(0,0,0),hx,f,hz)
    m.at['rest']=len(m.v)
    # ---- the sword
    if 'swT' in J and J.get('swF',A(1))[0]>.5:
        g,tip=J['swP'],J['swT']+unit(J['swT']-J['swP'])*.8;d=unit(tip-g);LL=np.linalg.norm(tip-g);side=J.get('swS');sx=unit(np.cross(d,cx if abs(d.dot(cx))<.9 else up)) if side is None else unit(side-d*side.dot(d));sy=np.cross(d,sx);m.line=.35
        m.oval('guard',g-d*1.24,(sx,sy,d),(1.1,.82,1.08),12,6);m.tube('grip',[g-d*.6,g+d*5.,g+d*9.],[.62,.72,.62],8)
        m.loft('guard',[(g+d*(9.3+abs(x)*.12)+sx*x,d*r,sy*r*.9) for x,r in ((-4.6,.55),(-4.,.45),(-1.,.5),(1.,.5),(4.,.45),(4.6,.55))],8)
        m.line=.3;m.loft('blade',[(g+d*l,sx*w,sy*t) for l,w,t in ((9.6,1.3,.65),(LL*.6,1.2,.6),(LL-3.,1.,.5),(LL,.15,.15))],4)
    return m
def joints(z,job): return {str(n):p.astype(float) for n,p in zip(z['names'],z[job]) if np.isfinite(p).all()}
figure=build
