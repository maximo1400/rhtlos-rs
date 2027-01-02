"""The officer (Officier B00-B04), built on the fitted joints; bones never change length. x right, y forward, z up; 1 = one original pixel.
Bald broad man: chain-mail shirt with a coloured hem, thin belt, cloth sleeves ending in a bright band, dark gauntlets, steel legs with bright knees, dark boots, sword on the left hip.
One shape for all five; c0..c4 hold the colours. scA, scB: mouth and tip of the scabbard; swT: tip of the drawn sword, in the right hand."""
from math import exp,cos,sin,pi,tau,radians
import numpy as np
A=lambda *v:np.array(v,float)
def unit(v): return v/np.maximum(np.linalg.norm(v,axis=-1,keepdims=True),1e-9)
def lerp(a,b,t): return a+(b-a)*t
class Mesh:
    def __init__(s): s.v=[];s.f=[];s.m=[];s.t=[];s.d=[];s.w=[];s.k=0;s.at={};s.line=.3   # d: painted shade; w: width of the dark outline
    def grid(s,P,mat,dark=0.,closed=False,caps=(0,0),rest=None,line=None):
        """Points P (rows, columns, 3); the outside is where (down x across) points. mat: name or f(i,j) for the face below-right of a point."""
        P=np.asarray(P,float);n,m=P.shape[:2];b=len(s.v);s.k+=1;R=np.asarray(rest if rest is not None else P-P.mean((0,1)),float)+[s.k*17.3,0,0]
        for i in range(n):
            for j in range(m): s.v.append(P[i,j]);s.t.append(tuple(R[i,j]));s.d.append(dark(i,j) if callable(dark) else float(dark));s.w.append(s.line if line is None else line)
        c=m if closed else m-1
        for i in range(n-1):
            for j in range(c): q=(j+1)%m;s.f.append((b+i*m+j,b+(i+1)*m+j,b+(i+1)*m+q,b+i*m+q));s.m.append(mat(i,j) if callable(mat) else mat)
        for e,(i,rev) in enumerate(((0,1),(n-1,0))):
            if caps[e]:
                o=len(s.v);s.v.append(P[i].mean(0));s.t.append(tuple(R[i].mean(0)));s.d.append(s.d[b+i*m]);s.w.append(s.w[b])
                for j in range(c): q=(b+i*m+j,b+i*m+(j+1)%m,o);s.f.append(q if rev else q[::-1]);s.m.append(caps[e] if isinstance(caps[e],str) else mat(max(i-1,0),j) if callable(mat) else mat)
    def sheet(s,P,out,inn,rim,th=.7,dark=0.,rest=None):
        """A cloth with two sides: closed all round, so it gets its outline. th: thickness, inwards."""
        P=np.asarray(P,float);n,m=P.shape[:2];du=np.gradient(P,axis=0);dv=np.gradient(P,axis=1);N=unit(np.cross(du,dv));I=P-N*th
        R=np.asarray(rest if rest is not None else P,float);dk=dark if callable(dark) else (lambda i,j:dark)
        # one closed band across: outside left to right, then inside right to left
        B=np.concatenate([P,I[:,::-1]],1);Rb=np.concatenate([R,R[:,::-1]],1)
        s.grid(np.concatenate([B[:1],B,B[-1:]]) if 0 else B,lambda i,j:(out(i,j) if callable(out) else out) if j<m-1 else rim if j in(m-1,2*m-1) else (inn(i,2*m-2-j) if callable(inn) else inn),lambda i,j:dk(i,min(j,2*m-1-j)),True,(0,0),Rb)
        b=len(s.v)-n*2*m
        for i,rev in ((0,1),(n-1,0)):
            for j in range(m-1): a_,b_,c_,d_=b+i*2*m+j,b+i*2*m+j+1,b+i*2*m+2*m-2-j,b+i*2*m+2*m-1-j;s.f.append((a_,b_,c_,d_) if rev else (d_,c_,b_,a_));s.m.append(rim)
    def tube(s,mat,pts,rad,sides=6,up=A(0,0,1),caps=(1,1),dark=0.,twist=.5):
        pts=[np.asarray(p,float) for p in pts];o=[];x=None
        for i,p in enumerate(pts):
            z=unit(pts[min(i+1,len(pts)-1)]-pts[max(i-1,0)])
            if x is None: x=np.cross(up,z);x=unit(x if np.linalg.norm(x)>.1 else np.cross(A(0,1,0),z))
            x=unit(x-z*x.dot(z));y=np.cross(z,x);r=rad[i] if hasattr(rad,'__len__') else rad;rx,ry=r if hasattr(r,'__len__') else (r,r)
            o.append([p+x*rx*cos((j+twist)*tau/sides)-y*ry*sin((j+twist)*tau/sides) for j in range(sides)])
        s.grid(o,mat,dark,True,caps)
    def oval(s,mat,p,ax,r,sides=8,n=6):
        x,y,z=ax;s.grid([[p+z*r[2]*cos(pi*i/n)+max(sin(pi*i/n),.03)*(x*r[0]*cos((j+.5)*tau/sides)-y*r[1]*sin((j+.5)*tau/sides))*-1 for j in range(sides)] for i in range(n+1)],mat,0.,True,(1,1))
def up(g,k,ax=0):
    """k-1 points between, on a smooth curve through the given ones."""
    g=np.moveaxis(np.asarray(g,float),ax,0);e=np.concatenate([2*g[:1]-g[1:2],g,2*g[-1:]-g[-2:-1]]);o=[]
    for i in range(1,len(g)):
        a,b,c,d=e[i-1:i+3]
        for m in range(k): t=m/k;o.append(.5*(2*b+(c-a)*t+(2*a-5*b+4*c-d)*t*t+(3*b-a-3*c+d)*t**3))
    return np.moveaxis(np.array(o+[g[-1]]),0,ax)
def smooth(a,b,x): x=np.clip((x-a)/(b-a),0,1);return x*x*(3-2*x)
def joints(z,job): return {str(k):v.astype(float) for k,v in zip(z['names'],z[job]) if np.isfinite(v).all()}
BLADE=31.
COIF=False   # the black officer's close hood; set by c4
UP=radians(22)   # the fitted head, a ball, looks too far down
PATCH=np.random.default_rng(4).random(4000)   # uneven links
TW,TD,TY=(6.7,6.9,7.6,8.5,7.5),(4.7,4.5,4.9,5.1,4.3),(.2,.2,.3,.2,0.)
HH=(-.05,.22,.5,.78,1.)
def around(n,sq=.8):
    """n directions round a trunk with flat front, back and sides (sq: 1 round, less squarer), and the way travelled round it"""
    a=np.array([-pi/2+(j+.5)*tau/n for j in range(n)]);c,s=np.cos(a),np.sin(a);return np.sign(c)*np.abs(c)**sq,np.sign(s)*np.abs(s)**sq,a
ROW=1.15   # height of a row of links in paint.py's 'rings'
def coat(m,rows,s,z,dark,caps=(0,0)):
    """The mail: rows of points cut into half rows of links. The texture's middle number swings from 0 in a row to its edge, so every link is a rounded glint, each row shifted by one. s: way round (columns), z: height of each given row in links' measure."""
    rows=np.asarray(rows,float);rows=np.concatenate([rows,rows[:,:1]],1);z=np.asarray(z,float);s=np.asarray(s,float);s=s-s[0];s=s*np.rint(s[-1]/2.3)*2.3/s[-1];n,c=rows.shape[:2];up_=z[-1]>z[0];lo,hi=min(z[0],z[-1]),max(z[0],z[-1]);h=ROW/2;zz=np.arange(np.floor(lo/h),np.ceil(hi/h)+1)*h;f=np.interp(np.clip(zz,lo,hi),z if up_ else z[::-1],np.arange(n) if up_ else np.arange(n)[::-1])
    if not up_: zz,f=zz[::-1],f[::-1]
    i=np.minimum(f.astype(int),n-2);t=(f-i)[:,None,None];P=rows[i]*(1-t)+rows[i+1]*t;k=np.rint(zz/h).astype(int);y=np.where(k%2,0.,.5*ROW);R=np.stack(np.broadcast_arrays(s[None],(y*.95)[:,None],zz[:,None]),-1)
    w=PATCH[:len(zz)*c].reshape(-1,c).copy();w[:,-1]=w[:,0];m.grid(P,'mail',lambda a,b:dark(f[a],b%(c-1))+.40*(w[a,b]-.55),False,caps,R)
def build(J, mesh=Mesh, head_builder=None):
    m=mesh();P,C=J['pelvis'],J['chest'];X=unit(J['hiR']-J['hiL']);Zp=unit(C-P);X=unit(X-Zp*X.dot(Zp));Yp=np.cross(Zp,X);Xc=unit(J['shR']-J['shL']);Zc=unit(J['neck']-C);Zc=unit(Zc-Xc*Zc.dot(Xc));Yc=np.cross(Zc,Xc);n=64;cx,sx,an=around(n)
    m.torso=(C,Xc,Yc,Zc)
    def br(h,k=1.,g=0.):
        w,d,y=[np.interp(h,HH,q) for q in (TW,TD,TY)];x=unit(lerp(X,Xc,h));y_=unit(lerp(Yp,Yc,h));return np.array([lerp(P,C,h)+x*(w*k+g)*a+y_*((d*k+g)*b+y) for a,b in zip(cx,sx)])
    flip=lambda R:np.asarray(R)[:,::-1]
    # ---- legs
    for s,q in (('L',-1),('R',1)): leg(m,J,s,q,X,Zp)
    # ---- skirt of the mail shirt, round both thighs; coloured hem, cut a little lower in front of a lifted knee
    hR,hL,kR,kL=[J[k] for k in ('hiR','hiL','knR','knL')];z=unit(unit(hR-kR)+unit(hL-kL)+Zp*.5)
    def sk(t,w,d,g=0.):
        a,b=lerp(hR,kR,t),lerp(hL,kL,t);c=(a+b)/2;v=(a-b)/2;x=unit(v+X*.5);y=unit(np.cross(z,x));y=y*(1 if y.dot(Yp)>-.2 else -1);return np.array([c+v*e+x*(w+g-2.82)*e+y*(d+g)*f for e,f in zip(cx,sx)])
    wv=lambda j:.05*sin(j*2.1)+.03*sin(j*3.7+1)
    top=[br(.30,1.0),br(.16,1.0),br(.03,1.0)];low=[sk(t,w,d) for t,w,d in ((.13,6.2,4.9),(.38,6.85,5.2))];S=np.array(top+[lerp(top[-1],low[0],.55),low[0],low[1]])
    out=unit(S-S.mean(1,keepdims=True));S=S+out*np.array([[.35*sin(j*tau*7/n)*q for j in range(n)] for q in (0,0,.3,.6,1,1)])[...,None]
    m.line=.3;m.grid(flip(S),'skirt',lambda i,j:.10*(j%4==1)*(i>1)+(.12 if i==0 else 0),True,(0,0))
    e=S[-1];c=e.mean(0);dn=unit(S[-1]-S[-2]);o=unit(e-c);H=np.array([e-dn*.5+o*.25,e+dn*.2+o*.5,e+dn*1.9+o*.45,e+dn*2.15-o*.3,e-dn*.6-o*.5]);m.line=.2
    m.grid(flip(H),lambda i,j:('hem' if i==1 else 'brass') if i<3 else 'inside',lambda i,j:.08*(j%4==1),True,(0,'inside'))
    # ---- mail shirt: waist to shoulders, sloping to the neck
    nk=J['neck'];h=(.26,.40,.55,.70,.84,.95);T=[br(q) for q in h]
    def sl(k,w,d,y=0): return np.array([C+Zc*k+Xc*w*a+Yc*(d*b+y) for a,b in zip(cx,sx)])
    T+=[sl(.9,6.9,4.0),sl(2.0,4.9,3.3,.1),sl(3.3,3.3,3.0,.5),sl(3.9,2.4,2.4,.6)];zz=(0,2,4.2,6.4,8.6,10.4,12,14.2,16.6,17.8)
    w=np.r_[0,np.cumsum([np.hypot((cx[j+1]-cx[j])*7.6,(sx[j+1]-sx[j])*5) for j in range(-1,n-1)])];m.line=.3
    coat(m,flip(T),w,zz,lambda f,j:.10*max(0,1.5-f)+.26*(1-min(f,7)/7)-.06+.10*max(0,sin(an[n-1-j]*3+f*1.3))*(f<4)+.25*max(0,f-8),(0,1))
    # belt, buckle, and the strap that slants to the scabbard
    b=[br(.25,1.03,.1),br(.27,1.03,.45),br(.335,1.03,.45),br(.355,1.03,.1)];m.line=.12;m.grid(flip(b),'belt',lambda i,j:.1*(j%3==0),True)
    w,d,y=[np.interp(.3,HH,q) for q in (TW,TD,TY)];p=lerp(P,C,.3)+Yp*(d*1.03+y+.5);m.oval('brass',p,(X,Yp,Zp),(.95,.35,.8),4,4)
    st=[]
    for g,k in ((1.12,.1),(1.12,.5),(1.12,.5),(1.12,.1)): st.append([])
    for j in range(n):
        q=.13+.11*cx[n-1-j]   # high on her right, low on the left where the scabbard hangs
        for i,(dh,g) in enumerate(((.0,.1),(.012,.5),(.06,.5),(.075,.1))): st[i].append(br(q+dh,1.06,g)[n-1-j])
    m.grid(st,'belt',.05,True)
    (head_builder or head)(m,J,Xc,Yc,Zc)
    for s,q in (('L',-1),('R',1)): arm(m,J,s,q,Xc,Yc,Zc)
    sword(m,J,X,Yp)
    if 'arA' in J: a,b=J['arA'],J['arB'];d=unit(b-a);m.line=.08;m.tube('shaft',[a,b-d*2.5],.36,5);m.tube('feather',[b-d*2.8,b-d*2.2,b],[(.3,.3),(.75,.75),(.6,.6)],4)
    return m
def leg(m,J,s,q,X,Zp):
    h,k,a,t=[J[x+s] for x in ('hi','kn','an','to')];th=unit(k-h);sh=unit(a-k);kd=unit(k-lerp(h,a,.5)+np.cross(Zp,X)*.6);x_=unit(np.cross(kd,-sh));kd=unit(np.cross(-sh,x_)*-1) if np.cross(-sh,x_).dot(kd)<0 else unit(np.cross(-sh,x_))
    def part(mat,u,v,ts,rs,sides=8,up=None,dark=0.,caps=(1,1),line=.3): m.line=line;m.tube(mat,[lerp(u,v,w) for w in ts],rs,sides,kd if up is None else up,caps,dark)
    part('plate',h,k,(-.08,.25,.6,.86,1.),[3.1,3.2,3.0,2.7,2.5],8,dark=lambda i,j:.24+.12*(j<4)+.55*(PATCH[1500+i*8+j]-.5))
    part('plate',k,a,(-.06,.10,.30),[2.3,2.5,2.3],8,dark=.3)   # under the knee, seen from behind when it bends
    m.oval('knee',k+kd*.65-sh*.5,(np.cross(kd,-sh),kd,-sh),(2.5,2.3,2.6),8,4)
    part('boot',k,a,(.21,.25,.47,.52),[2.6,3.15,3.0,2.5])             # dark band below the knee
    part(lambda i,j:'greave' if j>=20 else 'boot',k,a,(.45,.51,.74,.81),[2.5,2.8,2.7,2.4],8,dark=lambda i,j:.05*(j%2))
    part('boot',k,a,(.75,.79,.9,1.02),[2.4,2.7,2.45,2.15])
    f=unit(t-a);u=-sh;u=unit(u-f*u.dot(f));m.line=.3;L=J['to'+s]-a;l=np.linalg.norm(L);b=a-u*.4
    m.tube('boot',[b-f*2.0-u*.5,b-f*1.2-u*.3,b+f*1.2-u*.4,b+f*(l*.62)-u*.9,b+f*(l+.5)-u*1.2,b+f*(l+1.7)-u*1.4],[(1.7,1.5),(2.3,2.3),(2.5,2.3),(2.45,1.9),(2.1,1.5),(1.4,.85)],8,u)
def arm(m,J,s,q,Xc,Yc,Zc):
    sh,el,wr,ha=[J[k+s] for k in ('sh','el','wr','ha')];ua=unit(el-sh);fa=unit(wr-el);bn=unit(np.cross(ua,fa)+Yc*.15*0+Zc*1e-3);bk=unit(np.cross(bn,ua));m.line=.3
    up_=Zc if abs(ua.dot(Zc))<.8 else -Xc*q
    # short sleeve of the mail shirt over the shoulder
    r=[(2.2,3.0),(3.25,3.5),(3.7,3.5),(3.55,3.4),(3.25,3.2)];pt=[sh-Xc*q*4.4+Zc*.9,sh-Xc*q*1.2+Zc*.55,sh+ua*.7,sh+ua*2.2,sh+ua*2.9]
    t_=Mesh();t_.tube('mail',pt,r,10,up_,caps=(0,0));coat(m,np.array(t_.v).reshape(5,10,3),np.arange(11)*2.3,(0,2.1,3.9,5.4,6.2),lambda f,j:.2*max(0,f-3),(1,1))
    m.tube('sleeve',[lerp(sh,el,.22),lerp(sh,el,.34),lerp(sh,el,.55),lerp(sh,el,.74)],[2.8,3.25,3.35,3.1],8,up_,dark=lambda i,j:.10*(j%2)+(.25 if i==0 else 0))
    m.line=.2;m.tube('hem',[lerp(sh,el,.72),lerp(sh,el,.76),lerp(sh,el,.88),lerp(sh,el,.92)],[2.7,3.4,3.35,2.7],8,up_)
    m.line=.3;m.tube('cuff',[lerp(sh,el,.88),lerp(sh,el,.97),el+fa*.4,lerp(el,wr,.26),lerp(el,wr,.30)],[2.35,2.55,2.6,2.5,2.2],8,up_)
    m.tube('glove',[lerp(el,wr,.24),lerp(el,wr,.28),lerp(el,wr,.6),wr],[2.3,2.65,2.35,1.9],8,up_)
    # hand: back of the hand, four fingers in one, thumb
    d=unit(ha-wr);x=unit(np.cross(d,Xc*q*.2-Yc) if abs(d.dot(Yc))<.9 else np.cross(d,Zc));y=np.cross(d,x);grip=s=='R' and 'swT' in J;m.line=.2
    if grip: g=unit(J['swT']-ha);y=unit(np.cross(d,g)) if abs(d.dot(g))<.95 else y;x=np.cross(y,d)
    m.tube('glove',[wr-d*.4,wr+d*.9,wr+d*2.4,wr+d*(3.5 if not grip else 3.9)],[(1.4,1.1),(1.5,1.04),(1.46,.94),(1.26,.72)],6,y)
    e=d*.3-y*.9 if not grip else -y*.95;p=wr+d*(3.3 if not grip else 3.6);m.tube('glove',[p,p+e*1.1,p+e*2.-d*(.8 if grip else 0)],[(1.6,.75),(1.5,.7),(1.2,.45)],6,d)
    i=-1 if (x.dot(Yc)<0) else 1;m.tube('glove',[wr+d*.9+x*i*1.3,wr+d*2.2+x*i*1.7-y*.4,wr+d*3.3+x*i*1.55-y*.9],[.75,.7,.45],5,y)
def head(m,J,Xc,Yc,Zc):
    o=J['head']
    f=unit(J['hdf']-o)
    u=unit(J['hdu']-o)
    x=unit(np.cross(f,u))
    u=np.cross(x,f)
    u=u*1.07
    pt=lambda a,b,h:o+x*a+f*b+u*h
    nk=J['neck']
    m.line=.14
    m.tube('skin',[nk-Zc*2.,nk,pt(0,-.55,-2.)],[(2.55,2.5),(2.22,2.22),(2.,2.1)],8,Yc,dark=.16)
    # Crown, temples, cheekbones, jaw angle and projecting chin.
    # Continuous temple contour. Only the front of the skull recedes at the eyes.
    rows=[(4.08,.14,-.42),(3.92,.95,-.46),(3.49,1.85,-.48),
          (2.82,2.4,-.46),(1.95,2.73,-.41),(1.16,2.84,-.35),
          (.67,2.86,-.31),(.16,2.87,-.27),(-.46,2.87,-.2),
          (-1.14,2.63,-.13),(-1.92,2.43,.04),(-2.66,2.39,.34),
          (-3.14,2.16,.83),(-3.58,1.57,1.36),(-3.81,.95,1.92),(-3.89,.24,2.15)]
    depth=[.2,1.24,2.28,2.98,3.36,3.52,3.55,3.54,3.43,3.12,2.91,2.7,2.38,1.95,1.32,.31]
    grid=[]
    a=np.arange(112)*(-tau/112)
    for h,w,center,d in up(np.column_stack([rows,depth]),7):
        v=w*np.sign(np.cos(a))*abs(np.cos(a))**.88
        y=center+d*np.sign(np.sin(a))*abs(np.sin(a))**.88
        def bulge(offset,level,width,height):
            return np.exp(-((abs(v)-offset)/width)**2-((h-level)/height)**2)
        face=np.maximum(0,np.sin(a))**2
        # Broad malar plane, shallow sockets, and a short nasolabial fold.
        y+=face*(.26*bulge(1.55,-.66,.81,.62)
            -.35*bulge(1.19,.08,.82,.48)+.23*bulge(1.06,.77,1.17,.48)
            +.22*bulge(0,-1.9,1.16,.62)+.26*bulge(0,-3.18,1.5,.54)
            -.14*bulge(1.58,-1.54,.67,.63)
            -.068*bulge(.85-.44*(h+1.22),-1.6,.18,.65)
            +.09*bulge(.56,.81,.35,.46)-.06*bulge(0,.98,.14,.53)
            -.065*bulge(0,-2.59,.88,.19))
        grid.append(o+v[:,None]*x+y[:,None]*f+h*u)
    m.grid(grid,'skin',0.,True,(1,1))
    m.line=.04
    ax=(x,f,u)
    for q in (-1,1):
        m.oval('ear',pt(q*2.79,-.28,-.4),ax,(.48,.65,.99),4,2)
        m.oval('crease',pt(q*3.14,-.22,-.37),ax,(.14,.38,.59),3,2)
        rim=np.linspace(-.83*np.pi,1.05*np.pi,24)
        m.tube('ear',[pt(q*3.1,-.27+.5*cos(t),-.34+.81*sin(t)) for t in rim],.104,3,x)
        m.tube('ear',[pt(q*3.25,-.44,-.74),pt(q*3.26,-.24,-.22),pt(q*3.19,-.4,.1)],[.09,.14,.07],3,x)
        m.oval('lid',pt(q*1.15,2.94,.08),ax,(.67,.25,.21),4,2)
        m.oval('eye',pt(q*1.1,3.17,.07),ax,(.22,.15,.181),3,2)
        for top in (-1,1):
            lid=[pt(q*(1.14+.67*t),3.15-.19*t-.19*t*t,.08+top*.18*(1-t*t)+.04*t)
                 for t in np.linspace(-1,1,9)]
            m.tube('crease' if top>0 else 'skin',lid,.075 if top>0 else .09,3,u)
        m.tube('brow',[pt(q*.34,3.46,.49),pt(q*.87,3.44,.61),pt(q*1.55,3.23,.71),pt(q*2.21,2.67,.61)],[.07,.19,.16,.035],4,u)
    m.tube('nose',[pt(0,3.17,.73),pt(0,3.37,.04),pt(0,4.03,-.69),pt(0,4.06,-.99),pt(0,3.13,-1.24)],
           [(.23,.22),(.32,.34),(.39,.39),(.48,.29),(.53,.18)],6,f)
    for q in (-1,1):
        m.oval('nose',pt(q*.44,3.59,-1.04),ax,(.31,.37,.235),3,2)
        m.oval('crease',pt(q*.4,3.88,-1.12),ax,(.16,.09,.073),3,2)
    m.tube('lip',[pt(-1.10,2.91,-2.16),pt(-.55,3.17,-2.01),pt(0,3.23,-2.01),pt(.55,3.17,-2.01),pt(1.10,2.91,-2.16)],[.052,.096,.1,.096,.052],4,u)
    m.oval('ear',pt(0,3.02,-2.29),ax,(.68,.19,.14),4,2)

def sword(m,J,X,Y):
    a,b=J['scA'],J['scB'];d=unit(b-a);x=unit(np.cross(d,X) if abs(d.dot(X))<.9 else np.cross(d,Y));y=np.cross(d,x);w=unit(np.cross(d,X-d*X.dot(d)));m.line=.2
    m.tube('scab',[a,lerp(a,b,.5),lerp(a,b,.94),b],[(1.45,.9),(1.4,.85),(1.2,.75),(.5,.4)],6,X);m.tube('brass',[a-d*.1,a+d*1.0],[(1.35,.85)]*2,6,X)
    if 'swT' in J: h=J['haR'];d=unit(J['swT']-h);v=unit(np.cross(d,J['wrR']-J['elR']));v=unit(np.cross(v,d)) if np.linalg.norm(np.cross(d,J['wrR']-J['elR']))>1 else unit(np.cross(d,X))
    else: h=a-d*2.9;v=w
    s=np.cross(d,v);m.tube('grip',[h-d*2.2,h,h+d*2.],[.6,.65,.6],6,v);m.oval('brass',h-d*2.8,(s,v,d),(.9,.75,.85),6,4)
    m.tube('guard',[h+d*2.2-v*3.,h+d*2.2,h+d*2.2+v*3.],[(.42,.42),(.55,.5),(.42,.42)],5,d)
    if 'swT' in J: m.line=.12;m.tube('blade',[h+d*2.4,h+d*(BLADE-3),h+d*BLADE],[(.34,.9),(.3,.72),(.08,.1)],4,v,twist=0)
figure=build
