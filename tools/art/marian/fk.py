"""Lady Marian as a jointed figure with cloth, fitted to all 16 views of a picture at once (after littlejohn/fk.py).
Bones have fixed lengths. The gown is a ring round both legs, so it follows them of itself. The cloak is a free sheet of NR x NC points
hung on the shoulders, held by its own edge lengths. Shared lengths, widths and colours: shape.pt (calib.py). One pose is NP numbers, see SL."""
import os,sys,time
from pathlib import Path
W_=Path(__file__).parent;R_=W_.parent/'robin';sys.path[:0]=['tools',str(W_)]
import numpy as np,torch
import look
from scipy.ndimage import binary_dilation,distance_transform_edt as edt
torch.set_num_threads(int(os.environ.get('NT','2')))
T_=lambda a:torch.tensor(np.asarray(a)).float()
un=lambda v:v/v.norm(dim=-1,keepdim=True).clamp(min=1e-6)
cr=lambda a,b:torch.linalg.cross(a,b,dim=-1);dt=lambda a,b:(a*b).sum(-1);relu=lambda v:v.clamp(min=0)
N=['pelvis','chest','neck','head','hdf','hdu']+[j+s for s in 'LR' for j in ('sh','el','wr','ha','hi','kn','an','to')];I={n:i for i,n in enumerate(N)}
cam=T_([0.6002493,-0.05280079,0.22576416]);GW,OX,OY=170,85,115
grid=torch.stack(torch.meshgrid(torch.arange(GW)+.5-OX,torch.arange(GW)+.5-OY,indexing='xy'),-1).float().reshape(-1,2)
BG=torch.tensor([.1,.75,.3])
bank=lambda a,k:look.byid[a][8]['frames'][k][0]
PAL=dict(cloak=(.32,.11,.12),white=(.94,.92,.88),lilac=(.74,.66,.84),lining=(.55,0.,.55),skin=(.9,.65,.32),shoe=(.24,.24,.45),brown=(.26,.1,.05))
def classes(rgb):
    """The painted regions of the original, without its light and shade. Returns colours and how sure they are."""
    c=rgb.astype(float);r,g,b=c[...,0],c[...,1],c[...,2];mx=c.max(-1);mn=c.min(-1);o=np.zeros(c.shape);w=np.ones(mx.shape)
    o[:]=PAL['cloak'];w[mx<34]=.35
    gown=(mn>62)&(mx-mn<.42*mx);o[gown]=PAL['white'];o[gown&(b>g+10)&(b>=r-2)]=PAL['lilac'];w[gown&(mx<140)]=.6
    o[(b>r+14)&(b>g+14)&(mx<160)]=PAL['shoe'];o[(r>55)&(b>55)&(g<.35*np.minimum(r,b))]=PAL['lining']
    o[(r>150)&(r>b*1.45)&(g>b*1.15)&(g<r*.93)]=PAL['skin'];w[(o==np.array(PAL['shoe'])).all(-1)]=3;w[(o==np.array(PAL['skin'])).all(-1)]=3;w[(o==np.array(PAL['lining'])).all(-1)]=1.5;return o.astype('f'),w.astype('f')
_c={};FAR={};HID={118,120}   # HID: a person beside her hides part of her
def views(a,k): return np.stack([look.cell(look.byid[a][d]['frames'][k],150-OX,150-OY,GW,GW)[0] for d in range(16)])
def load(a,k):
    """Colours, opaque mask, pixels worth looking at (near the figure; not beyond an edge where the original's picture was cut off), weights."""
    if (a,k) not in _c:
        V=views(a,k);m=V[...,3]==255;c,w=classes(V[...,:3]);T=T_(c)*T_(m)[...,None]+BG*(1-T_(m)[...,None]);near=[];far=[]
        for d in range(16):
            n=binary_dilation(m[d],iterations=6);f=look.byid[a][d]['frames'][k];W,H,_=look.B.decode(f[0] if d==8 else f[0]);x0,y0=f[2]-150+OX,f[3]-150+OY
            al=V[d][...,3]>0;cut=np.zeros_like(m[d])
            if a!=36 and al[:,x0].sum()>7: n[:,:x0]=0;cut[:,:x0]=1
            if a!=36 and al[:,min(x0+W-1,GW-1)].sum()>7: n[:,x0+W:]=0;cut[:,x0+W:]=1
            if al[min(y0+H-1,GW-1)].sum()>9: n[y0+H:]=0;cut[y0+H:]=1
            near.append(torch.tensor(np.flatnonzero(n)));far.append(np.minimum(edt(~(m[d]|cut)),40))
        FAR[a,k]=T_(np.stack(far))[:,None]
        _c[a,k]=T.reshape(16,-1,3),T_(m).reshape(16,-1),near,T_(np.where(m,w,.12 if a in HID else 1.)).reshape(16,-1)
    return _c[a,k]
# ---- shape. Lengths start from the sprite; she stands about 52 high
L=dict(hip=4.6,sh=10.5,th=13.,sn=13.5,ft=4.2,ua=8.,fa=7.4,hd=2.6,A0=5.2,B0=10.4,hx=.0,hy=1.2,hz=6.2)
NR,NC=8,9
CL_TOP=np.array([(-2.6,3.2,.5),(-5.8,2.6,-.4),(-6.6,.2,-.6),(-4.6,-2.6,.6),(0,-3.8,1.4)]);CL_TOP=np.concatenate([CL_TOP,CL_TOP[-2::-1]*[-1,1,1]])   # chest frame, from her left front edge round the back to the right
def cloak0():
    """The sheet as it hangs when she stands: rows from shoulder to hem, columns from her left edge round the back to the right (chest at 0)."""
    g=np.zeros((NR,NC,3));a=np.linspace(-1,1,NC)*np.radians(125)
    for i in range(NR):
        t=i/(NR-1);wx=6.6+2.2*t+(2.4*max(0,t-.8)/.2);wy=5.+.8*t;back=(9*max(0,t-.72)/.28)**1. if t>.72 else 0
        g[i,:,0]=wx*np.sin(a);g[i,:,1]=-wy*np.cos(a)-1.-back*np.clip(np.cos(a)+.25,0,1);g[i,:,2]=-min(t/.86,1)*36.5
    g[0]=CL_TOP;return g
SK=np.array([0,.14,.3,.46,.6,.74,.87,1.])   # rows of the skirt along the leg, hip to ankle
CA=np.radians([-90,-55,-22,0,22,55,90])
SH=dict(L={k:torch.tensor(float(v)) for k,v in L.items()},
 rw=T_([4.4,4.4,4.1,3.9,3.8,3.8,3.9,4.]),rd=T_([4.2,4.2,3.9,3.7,3.6,3.6,3.8,3.9]),hem=torch.tensor(1.),   # half width, half depth of the skirt round each leg; how far below the ankle it ends
 tw=T_([5.6,4.2,3.8,4.3,3.8]),td=T_([4.6,3.6,3.6,3.9,3.]),ty=T_([.3,.4,.5,.4,0.]),   # body rings, hip to collar
 top=T_(CL_TOP),row=T_(np.full((NR-1,NC//2+1),6.)),col=T_(np.full((NR,NC//2),3.)),thick=torch.tensor(1.7),
 hood=T_([(2.2,0,-1.2,2.8),(2.4,.8,1.2,2.8),(1.6,-1.4,2.2,2.7),(1.2,2.4,2.8,2.),(2.6,-1.,-3.,2.4),(1.2,-2.,-2.,2.8),(1.6,3.4,1.4,1.6)]),face=T_([(0,2.4,-1.2,1.7),(0,1.8,-2.8,1.5)]))
g0=cloak0();SH['row']=T_([[np.linalg.norm(g0[i+1,j]-g0[i,j]) for j in range(NC//2+1)] for i in range(NR-1)]);SH['col']=T_([[np.linalg.norm(g0[i,j+1]-g0[i,j]) for j in range(NC//2)] for i in range(NR)])
SH0={k:({q:x.clone() for q,x in v.items()} if isinstance(v,dict) else v.clone()) for k,v in SH.items()}
if (W_/'shape.pt').exists() and '--fresh' not in sys.argv: SH=torch.load(W_/'shape.pt')
SL=dict(root=slice(0,3),pel=slice(3,9),che=slice(9,15),hea=slice(15,21),limb=slice(21,57),sp=slice(57,58),hof=slice(58,61),clo=slice(61,61+NR*NC*3),wep=slice(61+NR*NC*3,68+NR*NC*3));NP=68+NR*NC*3   # wep: way of the sword, or up along the bow (3), towards its string (3), how far that is drawn; fk.WEP says which
HAND='haL';WEP='';FLOOR=1.;BLADE,BOW,BEND=18.,17.,7.
def frame6(v):
    x=un(v[...,:3]);z=v[...,3:];z=un(z-x*dt(z,x)[...,None]);return torch.stack([x,cr(z,x),z],-1)
mul=lambda R,v:torch.einsum('sij,j->si',R,v) if v.dim()==1 else torch.einsum('sij,sj->si',R,v)
def joints(p,S=None):
    L=(S or SH)['L'];s_=p.shape[0];g=lambda n:p[:,SL[n]];Rp,Rc,Rh=frame6(g('pel')),frame6(g('che')),frame6(g('hea'));l=un(g('limb').reshape(s_,12,3));o={}
    h=g('root');k=1+g('sp')*.1;s=h+(Rp[...,2]*L['A0']+Rc[...,2]*L['B0'])*k;HD=torch.stack([L['hx'],L['hy'],L['hz']])
    o['pelvis']=h;o['chest']=s;o['neck']=s+Rc[...,2]*2.6;o['head']=s+mul(Rc,HD+g('hof'));o['hdf']=o['head']+10*Rh[...,1];o['hdu']=o['head']+10*Rh[...,2]
    for q,c in ((-1,'L'),(1,'R')):
        i=0 if c=='L' else 3
        o['hi'+c]=h+Rp[...,0]*q*L['hip']/2;o['kn'+c]=o['hi'+c]+l[:,i]*L['th'];o['an'+c]=o['kn'+c]+l[:,i+1]*L['sn'];o['to'+c]=o['an'+c]+l[:,i+2]*L['ft']
        o['sh'+c]=s+Rc[...,0]*q*L['sh']/2;o['el'+c]=o['sh'+c]+l[:,i+6]*L['ua'];o['wr'+c]=o['el'+c]+l[:,i+7]*L['fa'];o['ha'+c]=o['wr'+c]+l[:,i+8]*L['hd']
    return torch.stack([o[n] for n in N],1),(Rp,Rc,Rh,l)
def skirt(J,F,S):
    """Points round both legs: (s, rows, 20, 3); columns: right leg back to front (7), middle front (3), left leg front to back (7), middle back (3)."""
    Rp,l=F[0],F[3];o=[];x=Rp[...,0];LL=S['L'];n=len(SK)
    T=T_(SK)
    for c,i,q in (('R',3,1.),('L',0,-1.)):
        hi,kn,an=J[:,I['hi'+c]],J[:,I['kn'+c]],J[:,I['an'+c]];t,s=l[:,i],l[:,i+1];u=T*(LL['th']+LL['sn'])
        on=(u<=LL['th'])[None,:,None];p=torch.where(on,hi[:,None]+t[:,None]*u[None,:,None],kn[:,None]+s[:,None]*(u-LL['th'])[None,:,None])
        w=torch.sigmoid((u-LL['th'])/1.6)[None,:,None];d=un(t[:,None]*(1-w)+s[:,None]*w);p=p+d*(T**4)[None,:,None]*S['hem'];side=un(x[:,None]-d*dt(x[:,None],d)[...,None]);f=cr(d,-side)
        a=T_(CA);rng=p[:,:,None]+side[:,:,None]*q*torch.cos(a)[None,None,:,None]*S['rw'][None,:,None,None]+f[:,:,None]*torch.sin(a)[None,None,:,None]*S['rd'][None,:,None,None];o.append(rng)
    R,Lf=o;b=lambda u,v:torch.cat([u*(1-t)+v*t for t in (.25,.5,.75)],2);return torch.cat([R,b(R[:,:,-1:],Lf[:,:,-1:]),Lf.flip(2),b(Lf[:,:,:1],R[:,:,:1])],2)
def body(J,F,S,n=12):
    Rp,Rc=F[0],F[1];P,C=J[:,I['pelvis']],J[:,I['chest']];h=T_([-.12,.22,.5,.78,1.02]);R=(Rp[:,None]*(1-h)[None,:,None,None]+Rc[:,None]*h[None,:,None,None]);c=P[:,None]+(C-P)[:,None]*h[None,:,None]
    a=torch.arange(n)*2*np.pi/n;X,Y=un(R[...,0]),un(R[...,1]);r=1.6
    return c[:,:,None]+X[:,:,None]*(torch.cos(a)[None,None,:,None]*(S['tw']-r)[None,:,None,None])+Y[:,:,None]*(torch.sin(a)[None,None,:,None]*(S['td']-r)[None,:,None,None]+S['ty'][None,:,None,None])
def cloak(p,J): return p[:,SL['clo']].reshape(-1,NR,NC,3)+J[:,I['chest']][:,None,None]
def weapon(p,J,n=15,which=None):
    """Points along the sword in her right hand, or along the bow in her left and its string."""
    w=p[:,SL['wep']];which=which or WEP
    if which=='sword': return J[:,I['haR']][:,None]+un(w[:,:3])[:,None]*(torch.linspace(0,1,n)*BLADE)[None,:,None]
    u=un(w[:,:3]);v=un(w[:,3:6]-u*dt(w[:,3:6],u)[:,None]);t=torch.linspace(-1,1,n);G=J[:,I[HAND]];b=G[:,None]+u[:,None]*(t*BOW)[None,:,None]+v[:,None]*(t**2*BEND)[None,:,None]
    K=G+v*(BEND+w[:,6:]*3);q=torch.linspace(.1,1,6)[None,:,None];return torch.cat([b,b[:,:1]*(1-q)+K[:,None]*q,b[:,-1:]*(1-q)+K[:,None]*q],1)
UPR,UPC=2,2
def up(g,k,ax):
    """Points between, on a smooth curve."""
    g=g.movedim(ax,0);n=len(g);e=torch.cat([2*g[:1]-g[1:2],g,2*g[-1:]-g[-2:-1]]);o=[]
    for i in range(1,n):
        a,b,c,d=e[i-1],e[i],e[i+1],e[i+2]
        for m in range(k): t=m/k;o.append(.5*(2*b+(c-a)*t+(2*a-5*b+4*c-d)*t*t+(3*b-a-3*c+d)*t**3))
    return torch.stack(o+[g[-1]]).movedim(0,ax)
C_=lambda n:T_(PAL[n])
def blobs(p,J,F,S=None):
    """Centres, radii, colours outside and inside, normals (0: the same from both sides)."""
    S=S or SH;n=J.shape[0];cs,rs,co,ci,no=[],[],[],[],[]
    def add(c,r,a,b=None,nn=None): k=c.shape[1];cs.append(c);rs.append(r.expand(k) if torch.is_tensor(r) else torch.full((k,),float(r)));a=a if a.dim()==2 else a[None].expand(k,3);co.append(a);ci.append(a if b is None else b[None].expand(k,3));no.append(torch.zeros_like(c) if nn is None else nn)
    sk=up(skirt(J,F,S),2,1);m=sk.shape[1];cen=sk.mean(2,keepdim=True);v=sk-cen
    # the rows of points stand inside the cloth by the blob's radius
    nr=un(v-0*v);col=torch.stack([C_('white')]*20);col[[6,7,8,9,10,16,17,18,19,0]]=C_('lilac')
    add((sk-1.3*nr).reshape(n,-1,3),1.5,col.repeat(m,1))
    b=body(J,F,S);bc=torch.stack([C_('white')]*12);add(b.reshape(n,-1,3),1.7,bc.repeat(b.shape[1],1))
    for c in 'LR':
        t=torch.linspace(0,1,4)[None,:,None];q=lambda a,b_:J[:,I[a+c]][:,None]*(1-t)+J[:,I[b_+c]][:,None]*t
        add(q('sh','el'),1.6,C_('white'));add(q('el','wr'),1.5,C_('white'));add(q('wr','ha')[:,2:],1.,C_('skin'));add(q('an','to'),1.15,C_('shoe'))
    H=J[:,I['head']];Rh=F[2];hd=S['hood'];both=torch.cat([hd,hd*T_([-1,1,1,1])]);add(H[:,None]+torch.einsum('sij,bj->sbi',Rh,both[:,:3]),1.,C_('cloak'));rs[-1]=both[:,3]
    fa=S['face'];add(H[:,None]+torch.einsum('sij,bj->sbi',Rh,fa[:,:3]),1.,C_('skin'));rs[-1]=fa[:,3]
    g=up(up(cloak(p,J),UPR,1),UPC,2);du=torch.zeros_like(g);du[:,1:-1]=g[:,2:]-g[:,:-2];du[:,0]=g[:,1]-g[:,0];du[:,-1]=g[:,-1]-g[:,-2];dv=torch.zeros_like(g);dv[:,:,1:-1]=g[:,:,2:]-g[:,:,:-2];dv[:,:,0]=g[:,:,1]-g[:,:,0];dv[:,:,-1]=g[:,:,-1]-g[:,:,-2]
    if WEP: w=weapon(p,J);add(w,.75,T_([.8,.74,.66]))
    add(g.reshape(n,-1,3),S['thick'],C_('cloak'),C_('lining'),un(cr(du,dv)).reshape(n,-1,3))
    return torch.cat(cs,1),torch.cat(rs),torch.cat(co),torch.cat(ci),torch.cat(no,1)
TH=torch.arange(16)*np.pi/8;CO,SI=torch.cos(TH).float(),torch.sin(TH).float();sc,cc=torch.sin(cam[0]),torch.cos(cam[0])
def proj(C,d):
    c,s=CO[d][None,:,None],SI[d][None,:,None];x=C[:,None,:,0]*c+C[:,None,:,1]*s;y=-C[:,None,:,0]*s+C[:,None,:,1]*c;z=C[:,None,:,2]
    return x+cam[1],-(y*sc+z*cc)+cam[2],-y*cc+z*sc
KN=14
OUTW=float(os.environ.get('OUTW','.05'))
BENT=0.   # running: forearms carried forward, elbows bent
ARMW=5.4   # how far out the wrists stay, at least (arms.py lets them come in where she runs)
def image(p,J,F,d,pick,tau,gam,S=None):
    C,rad,co,ci,nn=blobs(p,J,F,S);X,Y,Zn=proj(C,d);q=grid[pick][None,:,:,None];n,K,Nb=X.shape
    c,s=CO[d][None,:,None],SI[d][None,:,None];face=-(-nn[:,None,:,0]*s+nn[:,None,:,1]*c)*cc+nn[:,None,:,2]*sc;f=torch.sigmoid(face*6)[...,None];col=co*f+ci*(1-f)
    with torch.no_grad(): D=((q[...,0]-X[:,:,None])**2+(q[...,1]-Y[:,:,None])**2).sqrt_().sub_(rad);ix=D.topk(KN,-1,largest=False,sorted=False)[1]
    fl=(ix+(torch.arange(n*K).view(n,K,1,1)*Nb)).view(-1);tk=lambda v:v.reshape(-1)[fl].view(ix.shape);X,Y,Zn=tk(X),tk(Y),tk(Zn);r=rad[ix];col=col.reshape(-1,3)[fl].view(*ix.shape,3)
    D2=(q[...,0]-X)**2+(q[...,1]-Y)**2+1e-4;e=(r-D2.sqrt())/tau;ls=torch.nn.functional.logsigmoid(-e);h=(r**2-D2).clamp(min=0).add(1e-3).sqrt()
    w=torch.softmax((Zn+h)/gam+5*torch.nn.functional.logsigmoid(e+1.5),-1);A=1-torch.exp(ls.sum(-1))
    return (w[...,None]*col).sum(-2)*A[...,None]+BG*(1-A[...,None]),A
def loss(p,J,F,fr,d,n,tau,gam,fixed=False,S=None):
    T,m,near,w=load(*fr);G=torch.Generator().manual_seed(0) if fixed else None
    pick=torch.stack([near[k][torch.randint(len(near[k]),(n,),generator=G)] for k in d]);dd=torch.tensor(d);im,A=image(p,J,F,dd,pick,tau,gam,S);ix=(dd[:,None],pick)
    # nothing of her lies far outside the picture
    X,Y,_=proj(blobs(p,J,F,S)[0],dd);g=torch.stack([(X+OX)/GW*2-1,(Y+OY)/GW*2-1],-1);n_=len(p);o=torch.nn.functional.grid_sample(FAR[fr][dd],g.transpose(0,1),align_corners=False,padding_mode='border')[:,0]
    return ((im-T[ix]).abs().mean(-1)*w[ix]+(A-m[ix])**2*(1. if fr[0] not in HID else torch.where(m[ix]>.5,1.,.12))).mean((1,2))+OUTW*(.3 if fr[0] in HID else 1.)*relu(o-.7).mean((0,2))
def cloth(p,J,F,S=None):
    """The cloak: hung on the shoulders, edges of its own length, no sharp folds, above the ground, outside the body."""
    S=S or SH;g=cloak(p,J);C=J[:,I['chest']];top=C[:,None]+torch.einsum('sij,bj->sbi',F[1],S['top']);o=.12*((g[:,0]-top)**2).sum(-1).mean(1)
    row=torch.cat([S['row'],S['row'][:,:-1].flip(1)],1);col=torch.cat([S['col'],S['col'].flip(1)],1)
    er=(g[:,1:]-g[:,:-1]).norm(dim=-1);ec=(g[:,:,1:]-g[:,:,:-1]).norm(dim=-1);o=o+.05*((er-row)**2).mean((1,2))+.05*((ec-col)**2).mean((1,2))
    o=o+.006*((g[:,2:]-2*g[:,1:-1]+g[:,:-2])**2).sum(-1).mean((1,2))+.006*((g[:,:,2:]-2*g[:,:,1:-1]+g[:,:,:-2])**2).sum(-1).mean((1,2))
    o=o+FLOOR*.05*(relu(1.-g[...,2])**2).mean((1,2))
    h=T_([0,.33,.66,1.]);P=J[:,I['pelvis']];ax=torch.cat([C[:,None]*(1-h)[None,:,None]+P[:,None]*h[None,:,None]]+[J[:,I[a+c]][:,None]*(1-h)[None,:,None]+J[:,I[b+c]][:,None]*h[None,:,None] for c in 'LR' for a,b in (('hi','kn'),('kn','an'))],1)
    dd=(g[:,1:].reshape(len(p),-1,1,3)-ax[:,None]).norm(dim=-1);return o+.06*(relu(4.8-dd)**2).sum(2).mean(1)
def natural(p,F):
    Rp,Rc,Rh,l=F;x,cx=Rp[...,0],Rc[...,0];o=0
    for i in (0,3):
        t,s,f=l[:,i],l[:,i+1],l[:,i+2];q=-1 if i==0 else 1
        o=o+relu(dt(cr(t,s),x)-.02)**2*6+relu(-.75-dt(t,s))**2*3
        xs=un(x-s*dt(x,s)[:,None]);fw=cr(xs,s);o=o+relu(.45-dt(f,fw))**2*2+relu(dt(f,s)-.75)**2*3+relu(-.45-dt(f,s))**2*3+relu(dt(f,xs).abs()-.35)**2*5
        o=o+relu(-.06-q*dt(t,x))**2*4+relu(-.1-q*dt(s,x))**2*4+relu(q*dt(s,x)-.4)**2*3+relu(q*dt(t,x)-.4)**2*3+relu(dt(t,Rp[...,2])-.7)**2*2+relu(dt(t,-Rp[...,1])-.6)**2*3
        u,f,h=l[:,i+6],l[:,i+7],l[:,i+8];o=o+relu(-.2-dt(cr(u,f),cx))**2*1.+relu(-.6-dt(u,f))**2*3+relu(.8-dt(f,h))**2*4+relu(-.4-q*dt(u,cx))**2*3+relu(dt(u,-Rc[...,1])-.75)**2*2+relu(q*dt(u,cx)-.75)**2
    o=o+relu(.6-dt(Rp[...,2],Rc[...,2]))**2*4+relu(.8-dt(x,cx))**2*4+relu(-dt(cr(Rp[...,2],Rc[...,2]),x)-.02+0.)**2*0
    o=o+relu(.55-dt(Rh[...,2],Rc[...,2]))**2*4+relu(.35-dt(Rh[...,1],Rc[...,1]))**2*4+relu(.85-dt(Rh[...,0],cx))**2*4
    for i,q in ((6,-1),(9,1)):   # the arms hang beside the body, not in it
        e=q*SH['L']['sh']/2+dt(l[:,i],cx)*SH['L']['ua'];h=e+dt(l[:,i+1],cx)*SH['L']['fa'];o=o+.025*relu(5.7-q*e)**2+.025*relu(ARMW-q*h)**2
        if BENT: o=o+BENT*(relu(dt(l[:,i],l[:,i+1])-.3)**2+relu(-.25-l[:,i+1,2])**2+relu(.3-dt(l[:,i+1],Rc[...,1]))**2)
    return o+p[:,57]**2*.6+(p[:,SL['hof']]**2).sum(1)*.05
def lrs_(lr=1.):
    v=torch.full((NP,),.035)*lr;v[SL['root']]=.16*lr;v[SL['sp']]=.1*lr;v[SL['hof']]=.05*lr;v[SL['clo']]=.22*lr;v[SL['wep']]=.012*lr;return v
def reg(p,J,F,S=None,floor=.004): return .03*natural(p,F)+cloth(p,J,F,S)*.5+FLOOR*floor*sum(relu(.4-J[:,I[n_],2])**2 for n_ in ('toL','toR','anL','anR'))
def fit(P,fr,n,lr=1.,dirs=range(16),px=300,tau=(1.,.45),gam=(2.,.8),dk=2,keep=None,kw=0.):
    lrs=lrs_(lr);P=(P.clone()/lrs).requires_grad_();opt=torch.optim.Adam([P],lr=1.,betas=(.85,.98));dirs=list(dirs)
    for i in range(n):
        t=i/n
        for g in opt.param_groups: g['lr']=1-.85*t
        p=P*lrs;J,F=joints(p);e=loss(p,J,F,fr,dirs[i%dk::dk],px,tau[0]+(tau[1]-tau[0])*t,gam[0]+(gam[1]-gam[0])*t)+reg(p,J,F)
        if keep is not None: e=e+kw*((p-keep)[:,:61]**2).mean(1)
        e.sum().backward();opt.step();opt.zero_grad()
    P=(P*lrs).detach();return P,score(P,fr,dirs)
def score(P,fr,dirs=range(16),n=900,tau=.4,gam=.8):
    with torch.no_grad(): return torch.cat([(lambda J,F:loss(p,J,F,fr,list(dirs),n,tau,gam,True)+reg(p,J,F))(*joints(p)) for p in P.split(4)])
def quick(P,fr,n=70,tau=1.,gam=1.5):
    with torch.no_grad(): return torch.cat([(lambda J,F:loss(p,J,F,fr,list(range(0,16,3)),n,tau,gam,True)+reg(p,J,F))(*joints(p)) for p in P.split(24)])
def mirror_legs(P):
    P=P.clone();x=un(P[:,3:6]);f=lambda v:v-2*x*dt(v,x)[:,None];o=P.clone()
    for a in range(3): P[:,21+3*a:24+3*a]=f(o[:,30+3*a:33+3*a]);P[:,30+3*a:33+3*a]=f(o[:,21+3*a:24+3*a])
    return P
def cut_in(P,a,b,Q):
    """P with the numbers a:b of each of Q."""
    P=P.expand(len(Q),-1).clone();P[:,a:b]=Q[:,a:b];return P
def from_robin(names,J,scale=.9):
    g=lambda n:T_(J[names.index(n)]);h=(g('hiL')+g('hiR'))/2;s=(g('shL')+g('shR'))/2;sp=un(s-h);p=torch.zeros(NP);p[-7]=p[-3]=1.;p[SL['root']]=h*T_([1,1,scale])
    p[3:6]=un(g('hiR')-g('hiL'));p[6:9]=sp;p[9:12]=un(g('shR')-g('shL'));p[12:15]=sp;hd=g('head')
    f=un(g('hatf')-hd);u=un(sp+T_([0,0,.6]));x=un(cr(f,u));p[15:18]=x;p[18:21]=cr(x,f)
    for i,(a,b,c) in enumerate((('hi','kn','L'),('kn','an','L'),('an','to','L'),('hi','kn','R'),('kn','an','R'),('an','to','R'),('sh','el','L'),('el','wr','L'),('wr','ha','L'),('sh','el','R'),('el','wr','R'),('wr','ha','R'))): p[21+3*i:24+3*i]=un(g(b+c)-g(a+c))
    p[SL['clo']]=T_(g0).reshape(-1);return p
_z=np.load(R_/'poses_all.npz');_n=[str(v) for v in _z['names']]
def fly(P,ang,sag=.35):
    """Copies with the cloak streaming out behind by these angles (0: hangs)."""
    o=[]
    for a in ang:
        Q=P.clone();g=T_(g0).clone()[None].repeat(len(P),1,1,1);t=torch.linspace(0,1,NR)[None,:,None];b=a*(1-sag*t);c,s=torch.cos(b),torch.sin(b);y,z=g[...,1].clone(),g[...,2].clone();ys=y*(1-.5*t*min(a,1));h=-z
        g[...,1]=ys*c-h*s;g[...,2]=-h*c-ys*s*.6;Q[:,SL['clo']]=g.reshape(len(P),-1) if a else P[:,SL['clo']];o.append(Q)
    return torch.cat(o)
def robin(a,k=None):
    v=[from_robin(_n,_z[f'{a}_{i}']) for i in range(99) if f'{a}_{i}' in _z.files];return torch.stack(v) if k is None else v[k]
LINES=(('white',('pelvis','chest','head','hdf')),('red',('hiL','knL','anL','toL')),('cyan',('hiR','knR','anR','toR')),('red',('chest','shL','elL','wrL','haL')),('cyan',('chest','shR','elR','wrR','haR')))
def draw(Ps,frs,path,dirs=(8,4,0,12,10,6),Z=4,H=72,S=None):
    """Original, blobs, and the bones over the original; pictures below one another."""
    from PIL import Image,ImageDraw
    big_=[];al=torch.arange(GW*GW)[None]
    for P,fr in zip(Ps,frs):
        J,F=joints(P[None],S);T,m,_,_=load(*fr);V=views(*fr);rows=[]
        for d in dirs:
            x0,y0=OX-H//2+int(proj(J,torch.tensor([d]))[0][0,0].mean()),OY-int(H*.8)
            with torch.no_grad(): im=torch.cat([image(P[None],J,F,torch.tensor([d]),q,.25,.5,S)[0][0,0] for q in al.split(6000,1)])
            o=np.where(V[d][...,3:]==255,V[d][...,:3]/255.,(.47,.51,.39));b=im.reshape(GW,GW,3).numpy();b=np.where(abs(b-BG.numpy()).max(-1,keepdims=True)<.03,(.47,.51,.39),b)
            big=lambda a:Image.fromarray((a[y0:y0+H,x0:x0+H].clip(0,1)*255).astype('uint8')).resize((H*Z,H*Z),0);A,B_,C=big(o),big(b),big(o);X,Y,_=proj(J,torch.tensor([d]));q=lambda n:((X[0,0,I[n]].item()+OX-x0)*Z,(Y[0,0,I[n]].item()+OY-y0)*Z);dr=ImageDraw.Draw(C)
            for c,l in LINES: dr.line([q(n) for n in l],fill=c,width=2)
            rows.append(np.concatenate([np.asarray(v) for v in (A,B_,C)],0))
        big_.append(np.concatenate(rows,1))
    Image.fromarray(np.concatenate(big_,0)).save(path)
def lean(P,a):
    """The trunk bent forward by a, legs as they were."""
    c,s=float(np.cos(a)),float(np.sin(a));M=T_([[1,0,0],[0,c,s],[0,-s,c]]);P=P.clone()
    for i in (3,6,9,12): P[:,i:i+3]=P[:,i:i+3]@M.T
    return P
def solve(fr,starts,n1=110,n2=170,tops=5,leans=(0.,),drops=(0.,),flies=(0,),log=True,lr=.8):
    """The best of many starts: leaning, lowered, with the cloak streaming."""
    t0=time.time();c=torch.cat([lean(starts,a) for a in leans]);o=[]
    for d in drops: z=c.clone();z[:,2]+=d;o.append(z)
    c=fly(torch.cat(o),flies);s=quick(c,fr);k=s.argsort();ch=[]
    for i in k.tolist():
        if all((c[i]-c[j])[:61].norm()>.6 or (c[i]-c[j])[61:].norm()>20 for j in ch): ch.append(i)
        if len(ch)==tops: break
    c,s=fit(c[ch],fr,n1,px=140,dk=4,lr=1.3);p,s2=fit(c[s.argsort()[:2]],fr,n2,px=300,lr=lr);i=s2.argmin()
    if log: print(fr,[round(v,4) for v in s.tolist()],'->',[round(v,4) for v in s2.tolist()],round(time.time()-t0),flush=True)
    return p[i],s2[i].item()

def pose(P,legs=None,arms=None):
    """Legs and arms put by hand, both sides alike: directions seen from her left side's mirror, (outward, forward, up)."""
    P=P.clone();Rp,Rc=frame6(P[:,3:9]),frame6(P[:,9:15])
    for i,q in ((0,-1.),(3,1.)):
        for v,R,o in ((legs,Rp,21),(arms,Rc,39)):
            if v:
                for j,d in enumerate(v): P[:,o+3*(i+j):o+3+3*(i+j)]=un(torch.einsum('sij,j->si',R,T_([q*d[0],d[1],d[2]])))
    return P
DOWN=((.1,0,-1),(.06,-.05,-1),(.2,1,-.15));ARMS=[((.25,-.15,-1),(.0,.45,-1),(-.1,.5,-1)),((.45,.0,-1),(-.2,.7,-.7),(-.4,.8,-.4)),((.2,-.1,-1),(.1,.1,-1),(.1,.1,-1))]

def pad(P):
    """Poses saved before there were weapons."""
    if P.shape[-1]==NP: return P
    q=torch.zeros(*P.shape[:-1],7);q[...,0]=1;q[...,4]=1;return torch.cat([P,q],-1)
def along(P):
    """The cloak lying along the body, whichever way that is turned."""
    Q=P.clone();Q[:,SL['clo']]=torch.einsum('sij,rcj->src'+'i',frame6(P[:,9:15]),T_(g0)).reshape(len(P),-1);return Q
def settle(P,n=120):
    """The cloak alone brought to rest: its own lengths, off the body, above the ground; the figure stays."""
    P=P.detach();a,b=SL['clo'].start,SL['clo'].stop;J,F=joints(P);g=cloak(P,J);g[...,2]=g[...,2].clamp(min=1.2);x=(g-J[:,I['chest']][:,None,None]).reshape(len(P),-1).clone().requires_grad_();o=torch.optim.Adam([x],lr=.5)
    for i in range(n):
        for q in o.param_groups: q['lr']=.5*(1-.8*i/n)
        l=cloth(torch.cat([P[:,:a],x,P[:,b:]],1),J,F).sum();l.backward();o.step();o.zero_grad()
    return torch.cat([P[:,:a],x.detach(),P[:,b:]],1)
def turn(P,ax,a):
    """The whole of her turned about her pelvis: ax 0 across, 1 forward, 2 upright."""
    c,s=float(np.cos(a)),float(np.sin(a));i,j=[(1,2),(2,0),(0,1)][ax];M=torch.eye(3);M[i,i]=M[j,j]=c;M[i,j]=-s;M[j,i]=s;P=P.clone();n=len(P)
    for o,e in ((3,57),(61,277),(277,283)): P[:,o:e]=(P[:,o:e].reshape(n,-1,3)@M.T).reshape(n,-1)
    return P
def recentre(P,fr):
    """Moved so that the middle of its blobs lies on the middle of the picture in every view."""
    T,m,_,_=load(*fr);M=[];b=[]
    for k in range(16):
        xy=(grid*m[k][:,None]).sum(0)/m[k].sum();M+=[[CO[k],SI[k],0],[SI[k]*sc,-CO[k]*sc,-cc]];b+=[xy[0]-cam[1],xy[1]-cam[2]]
    c=torch.linalg.lstsq(torch.tensor(M),torch.tensor(b)[:,None]).solution[:,0]
    with torch.no_grad(): J,F=joints(P);C=blobs(P,J,F)[0].mean(1)
    P=P.clone();P[:,:3]+=c-C;return P
def find_weapon(p,fr,which,n=6000,seed=3):
    """The way of sword or bow from the hand: along pixels the figure leaves unexplained. Returns the pose with it, and how far off its points lie on average (pixels, at most 4)."""
    global WEP
    from scipy.ndimage import distance_transform_edt as edt
    old,WEP=WEP,'';p=p[None];J,F=joints(p);T,m,near,_=load(*fr);D=[]
    for d in range(16):
        q=near[d][None]
        with torch.no_grad(): A=image(p,J,F,torch.tensor([d]),q,.3,.5)[1][0,0]
        full=torch.zeros(GW*GW);full[near[d]]=A;on=m[d].reshape(GW,GW).numpy()>0;fig=full.reshape(GW,GW).numpy()>.6;D.append(np.where(on&fig,.8 if which=='sword' else 1.2,np.minimum(edt(~(on&~fig)),4)))
    WEP=old;D=T_(np.stack(D));al=torch.arange(16);G=torch.Generator().manual_seed(seed)
    def sc_(W):
        o=[]
        for w in W.split(1500):
            q=p.repeat(len(w),1);q[:,SL['wep']]=w;c=weapon(q,J.expand(len(w),-1,-1),9 if which=='sword' else 11,which)
            if which=='bow': c=c[:,:11]
            X,Y,_=proj(c,al);o.append(D[al[None,:,None],(Y+OY).long().clamp(0,GW-1),(X+OX).long().clamp(0,GW-1)].mean((1,2))+.02*relu(-c[...,2]).mean(1))
        return torch.cat(o)
    W=torch.randn(n,7,generator=G);W[:,6]=0;W[0]=p[0,SL['wep']];s=sc_(W);k=s.argsort()[:30];W,s=W[k],s[k];sg=.25
    for _ in range(40):
        N_=torch.cat([W,W.repeat(8,1)+torch.randn(240,7,generator=G)*sg]);N_[:,:3]=un(N_[:,:3]);N_[:,3:6]=un(N_[:,3:6]);N_[:,6]=0;s=sc_(N_);k=s.argsort()[:30];W,s=N_[k],s[k];sg*=.92
    p=p.clone();p[0,SL['wep']]=W[0];return p[0],s[0].item()
