"""Lady Marian in the original's costume, built round the fitted joints (the manner of robin/model.py). x right, y forward, z up; 1 = one original pixel.
Cloth is laid in grids: the gown in rings round both legs, the cloak on the fitted points c0..c71 (8 rows, 9 columns from her left front edge round the back)."""
from math import exp,cos,sin,pi,tau,radians
from pathlib import Path
import numpy as np
A=lambda *v:np.array(v,float)
def unit(v): return v/np.maximum(np.linalg.norm(v,axis=-1,keepdims=True),1e-9)
def lerp(a,b,t): return a+(b-a)*t
Q_=dict(np.load(Path(__file__).parent/'shape.npz'));NR,NC=8,9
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

SK=A(0,.14,.3,.46,.6,.74,.87,1.)
def leg(J,s,q,X):
    """f(t, angle, wider): a point of the gown round this leg, t from hip 0 to hem 1."""
    hi,kn,an=[J[k+s] for k in ('hi','kn','an')];a,b=kn-hi,an-kn;la,lb=np.linalg.norm(a),np.linalg.norm(b);t_,s_=a/la,b/lb
    def f(t,ang,k=1.,dep=1.):
        u=t*(la+lb);p=hi+t_*u if u<=la else kn+s_*(u-la);w=1/(1+np.exp(-(u-la)/1.6));d=unit(t_*(1-w)+s_*w);p=p+d*max(t,0)**4*float(Q_['hem'])
        x=unit(X-d*d.dot(X));y=np.cross(x,d);tt=np.clip(t,0,1);return p+x*q*cos(ang)*np.interp(tt,SK,Q_['rw'])*k+y*sin(ang)*np.interp(tt,SK,Q_['rd'])*k*dep
    return f
def build(J, mesh_type=Mesh, sculpt=None):
    m=mesh_type();P,C=J['pelvis'],J['chest'];X=unit(J['hiR']-J['hiL']);Zp=unit(C-P);Xc=unit(J['shR']-J['shL']);Zc=unit(J['neck']-C);Yc=np.cross(Zc,Xc);Yp=unit(np.cross(Zp,X))
    fR,fL=leg(J,'R',1.,X),leg(J,'L',-1.,X)
    # ---- gown: one ring round both legs; white over the legs, lilac between them, a dark slit down either side where the stockinged leg shows
    apart=min(1.,max(0,np.linalg.norm(J['anR']-J['anL'])-5,1.6*np.linalg.norm(J['knR']-J['knL'])-6)/12);D=np.radians
    up_right=min(smooth(.45,.8,unit(J['kn'+c]-J['an'+c])[2]) for c in 'LR')
    def ring(t,k=1.,dep=1.,sl=None):
        sl=(3.5+25*apart*up_right*smooth(.02,.25,t)*smooth(.86,.6,t)) if sl is None else sl;an=D(A(-90,-68,-40,-sl,sl,40,68,90));r=[fR(t,a,k,dep) for a in an];l=[fL(t,a,k,dep) for a in an[::-1]];mid=lambda a,b:(a+b)/2
        return r+[mid(r[-1],l[0])]+l+[mid(l[-1],r[0])]   # 18: right back to front, middle, left front to back, middle
    T=np.linspace(-.13,1.,14);G=np.array([ring(t) for t in T])
    def gm(i,j):
        return 'slit' if j in(3,12) and .03<T[i]<.8 else 'lilac' if j in(0,6,7,8,9,15,16,17) else 'gown'
    fold={6:.10,7:.26,8:.05,9:.42,10:.10,11:.34,12:.2,2:.12,5:.10,16:.15,17:.15,0:.15}
    m.line=.3;m.grid(G,gm,lambda i,j:fold.get(j,0.)*smooth(0,.4,T[i])+.16*max(0,T[i]-.72)/.28,True,(0,'inside'))
    hem=np.array([[lerp(p,p+unit(p-c)*.16,1.) for p in r] for r,c in ((G[-1]+(G[-2]-G[-1])*.10,G[-1].mean(0)),(G[-1]+(G[-1]-G[-2])*.06,G[-1].mean(0)))]);m.line=.1;m.grid(hem,'trim',0.,True)
    # ---- the short tunic over the hips; its dark edge rises to the front
    an=D(A(-90,-60,-25,0,25,60,90));low=A(.22,.22,.22,.20,.15,.02,-.11);wa=.40
    def belt_at(ang,h=wa,k=1.):
        w,d,y=[np.interp(h,A(-.12,.22,.5,.78,1.02),Q_[n]) for n in ('tw','td','ty')];x=unit(lerp(X,Xc,h));y_=unit(lerp(Yp,Yc,h));return lerp(P,C,h)+x*w*k*cos(ang)+y_*(d*k*sin(ang)+y)
    cols=[];ang=[]
    for f,q in ((fR,1),(fL,-1)):
        o=[]
        for a,l in zip(an,low): o.append([belt_at(a if q>0 else pi-a,.36,1.02)]+[f(t,a,k_,k_) for t,k_ in zip(np.linspace(-.19,l,4),(.74,.92,1.02,1.05))])
        cols.append(np.array(o))
    R,Lf=cols;mid=lambda a,b:((a+b)/2)[None];ringc=np.concatenate([R,mid(R[-1],Lf[-1]),Lf[::-1],mid(Lf[0],R[0])]).swapaxes(0,1)   # rows, 16
    ringc=up(ringc,2,0);m.line=.12;m.grid(ringc,'gown',lambda i,j:.06*(j%3==0),True)
    e=ringc[-1];cen=e.mean(0);m.grid([e+(ringc[-2]-e)*.55+unit(e-cen)*.2,e+unit(e-cen)*.28,e-(ringc[-2]-e)*.25+unit(e-cen)*.12],'trim',0.,True)
    # ---- body
    H=A(.2,.34,.5,.64,.78,.9,1.02);sd=12;bust=A(0,.1,.35,1.2,1.35,.5,0)
    def br(h,b,k=1.):
        w,d,y=[np.interp(h,A(-.12,.22,.5,.78,1.02),Q_[n]) for n in ('tw','td','ty')];x=unit(lerp(X,Xc,h));y_=unit(lerp(Yp,Yc,h));o=[]
        for j in range(sd): a=-(j+.5)*tau/sd;s_=max(sin(a),0);o.append(lerp(P,C,h)+x*w*k*cos(a)+y_*(d*k*sin(a)+y+b*s_*(1 if abs(cos(a))>.3 else .8)))
        return o
    m.line=.12;m.grid([br(h,b) for h,b in zip(H,bust)],lambda i,j:'lilac' if i<4 and 7<=j<=9 else 'gown',lambda i,j:(.3,.35,.34,.22,0,0,0)[i],True)
    m.grid([br(.36,.05,1.04),br(.42,.05,1.08),br(.5,.05,1.04)],'lilac',.22,True)
    sash(m,fR,fL,belt_at,X,Zp,Yp)
    nk=J['neck'];m.tube('gown',[C-Zc*.3,C+Zc*1.1+Yc*.3],[(3.3,2.5),(2.2,1.8)],8,Yc);m.tube('skin',[C+Zc*.7+Yc*.4,nk+Zc*.2+Yc*.6,nk+Zc*2.6+Yc*.9],[(1.9,1.6),(1.05,1.05),(1.,1.)],7,Yc)
    for s in 'LR':
        an_,to=J['an'+s],J['to'+s];f=unit(to-an_);x=unit(np.cross(f,A(0,0,1)));u=np.cross(x,f);m.line=.2
        m.tube('shoe',[an_-f*1.2-u*.5,an_+f*.8-u*.2,an_+f*2.7-u*.6,an_+f*4.1-u*1.,an_+f*4.8-u*1.2],[(1.1,1.1),(1.4,1.35),(1.4,1.0),(1.0,.7),(.4,.35)],6,u)
    # ---- arms: plain sleeves, dark cuffs, small simple hands
    for s,q in (('L',-1),('R',1)):
        if 'shut' in J: continue
        sh,el,wr,ha=[J[k+s] for k in ('sh','el','wr','ha')];a=unit(wr-el);m.line=.2;m.at['up'+s]=len(m.v)
        m.tube('gown',[sh-Xc*q*.8+Zc*.2,lerp(sh,el,.35),lerp(sh,el,.8),lerp(el,wr,.12),lerp(el,wr,.3)],[1.6,1.6,1.4,1.45,1.6],6)
        m.at['lo'+s]=len(m.v);m.line=.16;m.tube('arm',[lerp(el,wr,.02),lerp(el,wr,.35),lerp(el,wr,.75),wr+a*.2],[.95,1.1,.95,.8],6)
        m.at['ha'+s]=len(m.v);d=unit(ha-wr);x=unit(np.cross(d,A(0,0,1)) if abs(d[2])<.9 else np.cross(d,Yc));y=np.cross(d,x);m.line=.14;m.tube('hand',[wr-d*.2,wr+d*.9,wr+d*2.2,wr+d*3.1],[(.7,.7),(.9,.65),(.8,.5),(.35,.3)],6,y)
    m.at['head']=len(m.v)
    (sculpt or head)(m,J,Xc,Yc,Zc);m.at['rest']=len(m.v)
    # ---- cloak
    g=np.array([J[f'c{i}'] for i in range(NR*NC)]).reshape(NR,NC,3);g=up(up(g,3,0),3,1);n,c=g.shape[:2];g=g+unit(np.cross(np.gradient(g,axis=0),np.gradient(g,axis=1)))*(OUT+.9*np.linspace(0,1,n)**3)[:,None,None];wd=1.2+.3*np.linspace(0,1,n)[:,None]**2;g[:,0]+=unit(g[:,0]-g[:,1])*wd;g[:,-1]+=unit(g[:,-1]-g[:,-2])*wd;g[-1]+=unit(g[-1]-g[-2])*(1.+RAG[:c])[:,None];nv=unit(np.cross(np.gradient(g,axis=0),np.gradient(g,axis=1)));g+=nv*(FOLD[:c][None]*smooth(.05,.8,np.linspace(0,1,n))[:,None])[...,None];g[...,2]=np.maximum(g[...,2],.35) if min(J['anL'][2],J['anR'][2])>-.8 else g[...,2]   # not while she hangs below a ledge
    nr=nk+Zc*.9-Yc*.3;cap=[]   # over the shoulders to the neck
    for j in range(c):
        a=lerp(radians(-84),radians(264),j/(c-1));cap.append(nr+(-Xc)*2.7*cos(a)*1.-Yc*2.5*sin(a))
    cap=np.array(cap);top=g[0];mid_=lerp(cap,top,.55)+Zc*.55+unit(top-cap)*.3;S=np.concatenate([cap[None],mid_[None],g]);dn=np.concatenate([[0,0],np.linspace(0,1,n)]);nn=len(S)
    rest=np.stack(np.broadcast_arrays(np.linspace(-14,14,c)[None],0*dn[:,None],-46*dn[:,None]),-1)
    ed=lambda j:abs(2*j/(c-1)-1);dz=np.gradient(S,axis=0);lie=1-np.abs(dz[...,2])/np.maximum(np.linalg.norm(dz,axis=-1),1e-6)   # 1 where the cloth lies flat
    m.line=.32;hang=np.linalg.norm((S[-1].mean(0)-S[2].mean(0))[:2])<15   # hanging, only her left side shows the bright lining, as in the original
    m.sheet(S,'cloak',lambda i,j:'inside' if hang and j>c*.3 else 'lining','cloak',.6,lambda i,j:.19-.52*smooth(.6,1.,dn[i])*(1-.5*ed(j))-.38*lie[i,j]*(i>2)+.12*smooth(.0,.06,dn[i])*(1-smooth(.1,.3,dn[i]))*(j%6==0)+(.5*exp(-((min(j,c-1)-5)/3.2)**2)*(1-.6*smooth(.8,1.,dn[i])) if hang else 0)+(.16 if FOLD[min(j,c-1)]<-.3 else -.04),rest)
    weapons(m,J)
    return m
FOLD=np.resize([.35,.1,-.55,.1,.4,-.1,-.5,.3,.1,-.45,.2],25)   # how far each column of the cloak stands out
RAG=np.resize([.2,.9,-.4,.6,0,.8,-.6],25)   # its uneven hem
BLADE,BOW,BEND=18.,17.,7.
OUT=1.5   # the fitted points lie this far inside the cloth
HOOD=[(2.1,3.7,3.9,-2.9,2.6),(1.2,4.6,4.6,-3.2,2.1),(-.6,5.2,4.6,-3.5,.8),(-3.0,4.7,3.9,-3.6,-.4),(-5.2,3.0,2.2,-3.7,-.4),(-6.9,1.0,-.2,-3.6,0)]
FACE=[(.4,1.0,1.5,1.7),(-.8,1.3,1.6,1.9),(-1.25,1.4,1.5,1.9),(-2.3,1.4,1.4,1.8),(-3.4,1.5,1.7,1.7),(-4.6,1.0,2.2,2.0)]
def head(m,J,Xc,Yc,Zc):
    # ---- hood: arches from the rim backwards; the rim leans over the eyes
    o=J['head'];hf=unit(J['hdf']-o);hu=unit(J['hdu']-o)
    if hf[2]<-.12: n_=unit(A(hf[0],hf[1],0));hx=np.cross(hf,hu);hf=unit(n_*.97-A(0,0,.12+.35*(-hf[2]-.12)));hx=unit(hx-hf*hx.dot(hf));hu=np.cross(hx,hf)   # bent forward she still looks ahead
    o=o+hu*.5+hf*.4;hx=np.cross(hf,hu);pt=lambda a,b,h:o+hx*a+hf*b+hu*h
    ar=[]
    for y,w,topz,bot,lean in A(*HOOD)*.95:
        r=[]
        for k in range(11):
            a=pi*k/10;x_=-cos(a);z_=sin(a);px=w*np.sign(x_)*abs(x_)**1.05;pz=bot+(topz-bot)*z_**.9;r.append(pt(px,y+lean*(pz-bot)/(topz-bot),pz))
        ar.append(r)
    H_=np.array(ar);m.line=.4;m.sheet(H_,'hood',lambda i,j:'lining' if i==0 and j in(1,8) else 'inside','hood',.55,lambda i,j:.03+.1*(j%2)+.75*smooth(2,0,min(j,10-j)),np.array(ar)*1.)
    if 'shut' in J: return
    # face: slim oval, brows, eyes, lips; long dark hair round it, falling to the breast
    m.line=.1;m.grid([[pt(w*cos((j+.5)*tau/10),y+d*sin((j+.5)*tau/10),z) for j in range(10)] for z,y,w,d in ((2.6,.2,1.3,1.5),(1.6,.5,2.1,2.1),(.2,.7,2.35,2.45),(-1.,.8,2.15,2.4),(-2.2,1.,1.55,2.1),(-3.1,1.2,.75,1.5))],'skin',0.,True,(1,1))
    for q in (-1,1): m.tube('eye',[pt(q*.45,3.02,-.05),pt(q*1.4,2.7,.05)],.2,4)
    m.tube('skin',[pt(0,3.1,.0),pt(0,3.6,-1.1)],[.2,.4],4);m.tube('lip',[pt(-.55,2.95,-1.95),pt(.55,2.95,-1.95)],.17,4)
    m.line=.18;nk=J['neck']
    for q in (-1,1):
        e=nk+Xc*q*2.9+Yc*2.9-Zc*3.4;m.tube('hair',[pt(q*.5,2.6,2.5),pt(q*2.0,2.2,1.3),pt(q*2.65,1.7,-1.2),lerp(pt(q*2.7,1.6,-3.2),nk+Xc*q*2.4+Yc*2.2-Zc*.4,.5),lerp(nk+Xc*q*2.4+Yc*2.2-Zc*.4,e,.45),e],[(.5,.5),(.8,1.),(1.,1.3),(1.1,1.2),(1.,.9),(.3,.3)],6)
        m.tube('hair',[pt(q*2.3,.6,1.),pt(q*2.9,.4,-1.6),lerp(pt(q*2.9,.2,-3.4),nk+Xc*q*3.4+Yc*.9-Zc*.2,.6),nk+Xc*q*3.9+Yc*2.1-Zc*2.6],[(.7,1.2),(.9,1.5),(1.,1.2),(.35,.5)],6)
def sash(m,fR,fL,at,X,Zp,Yp):
    """Wound low round the hips, lower on her right, its knot and two ends in front there."""
    m.line=.14;n=18;up_=[];lo=[]
    for j in range(n):
        a=-pi/2+j*tau/n;s_=cos(a);t=.02+.055*s_   # s_ 1: her right
        def on(t,k): p=fR(t,a,k,k) if s_>0 else fL(t,pi-a,k,k);q=(fR(t,pi/2 if sin(a)>0 else -pi/2,k,k)+fL(t,pi/2 if sin(a)>0 else -pi/2,k,k))/2;w=smooth(0,.35,abs(s_));return p*w+q*(1-w)
        up_.append(on(t-.075,1.05));lo.append(on(t-.022,1.09))
    up_,lo=np.array(up_),np.array(lo);md=(up_+lo)/2;c_=md.mean(0);m.grid(np.array([up_,md+unit(md-c_)*.35,lo]),'sash',lambda i,j:.12*(j%2),True)
    k=int(round((radians(62)+pi/2)/tau*n))%n;p=md[k]+unit(md[k]-c_)*.7;o=unit(md[k]-c_)
    m.oval('sash',p,(X,Yp,Zp),(.95,.8,.9),6,4)
    for d,l,w in ((-.35,6.5,.8),(.3,4.8,.7)): m.tube('sash',[p,p-Zp*l*.4+X*d*2+o*.5,p-Zp*l+X*d*4+o*.5],[(.4,.35),(w*.75,.3),(w*.65,.2)],4)
def weapons(m,J):
    """swT: tip of the sword in her right hand. bowU, bowD, bowK, bowV: tips, middle of the string, which way it bends; arrN, arrT: nock and tip of the arrow."""
    if 'swT' in J:
        h=J['haR'];d=unit(J['swT']-h);x=unit(np.cross(d,A(0,0,1) if abs(d[2])<.9 else A(0,1,0)));y=np.cross(d,x);m.line=.2
        m.tube('grip',[h-d*2.2,h+d*1.4],[.55,.5],6,y);m.tube('guard',[h+d*1.2-y*1.9,h+d*1.2+y*1.9],[.42,.42],5,x)
        m.line=.12;m.tube('blade',[h+d*1.4,h+d*(BLADE-3),h+d*BLADE],[(.32,.8),(.28,.65),(.08,.1)],4,y,twist=0)
    if 'bowU' in J:
        U,D,K=J['bowU'],J['bowD'],J['bowK'];G=J['haL'] if np.linalg.norm((U+D)/2-J['haL'])<np.linalg.norm((U+D)/2-J['haR']) else J['haR'];u=unit(U-D);v=(U+D)/2-G;n=16;t=np.linspace(-1,1,n+1);b=[G+(U-D)/2*q+v*q*q for q in t];m.line=.16
        m.tube('bow',b,[.36+.32*cos(q*pi/2)**.7 for q in t*.98],6);m.tube('grip',[b[n//2-1],b[n//2],b[n//2+1]],[.7,.75,.7],6)
        m.line=.04;m.tube('string',[U,K],.2,4);m.tube('string',[D,K],.2,4)
        if 'arrT' in J:
            T_=J['arrT'];K=J['arrN'];d=unit(T_-K);x=unit(np.cross(d,u));y=np.cross(d,x);m.line=.1;m.tube('arrow',[K,T_-d*1.6],.33,5);m.tube('grip',[T_-d*2,T_-d*1.6,T_],[.3,.7,.08],5)
            for k in range(3): w=x*cos(k*tau/3)+y*sin(k*tau/3);m.tube('fletch',[K+d*.6,K+d*1.3+w*.5,K+d*3.8+w*.55,K+d*5],[(.12,.4),(.12,.65),(.12,.55),(.1,.2)],4,np.cross(w,d))
    if 'phial' in J: p=J['phial'];m.line=.15;m.tube('phial',[p-A(0,0,1.3),p-A(0,0,.6),p+A(0,0,.5),p+A(0,0,1.),p+A(0,0,1.8)],[.7,1.1,1.,.45,.5],6)
    if 'purse' in J: p=J['purse'];m.line=.2;m.tube('strap',[p+A(0,0,z) for z in (-1.7,-1.3,-.4,.5,1.1,1.7)],[.5,1.25,1.55,1.2,.5,.85],8)
figure=build
