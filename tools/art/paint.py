"""paint.py FOLDER calibrate | FOLDER ANIM_FRAME...: paints a figure like the original sprites. Run in the engine's worktree with blender/bin/python.
Folds, grime, crevice shadow and dark edges give every pixel a tone; the tone picks its colour from the original's own pixels of that
material, dark to bright (FOLDER/tones.npz, made by calibrate). FOLDER needs model.py (joints, build), colors.py (C), poses.npz; optional
KIND in colors.py: material -> cloth|metal|mail|rings (chain mail)|hair|skin|blade|leather|print|flat.
A custom colors.shade(light, normal, painted) bypasses calibration and uses C directly. Output goes to out3."""
import sys,os,ctypes,time,io,contextlib;from pathlib import Path
H=Path(__file__).resolve().parent;D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D)]
try:import bpy
except ImportError:pass
import numpy as np;from math import *
from multiprocessing import get_context
from PIL import Image
from scipy.ndimage import gaussian_filter as blur,distance_transform_edt as edt,maximum_filter,minimum_filter
from model import build,joints
import colors
C=colors.C;KIND=dict(mail='mail',plate='metal',cap='metal',helm='metal',chain='metal',blade='blade',hair='hair',lock='hair',beard='hair',skin='skin',eye='flat',lip='flat',belt='leather',scab='leather',brass='metal2',lion='print',hem='print');KIND.update(getattr(colors,'KIND',{}))
G=ctypes.CDLL(str(H/'gbuf.so')).gbuf;G.argtypes=[ctypes.c_int]*2+[ctypes.c_void_p]*5
z=dict(np.load(D/'poses.npz'));cam=z['cam'];Q=4   # Q pixels to one of the original's
rng=np.random.default_rng(5);LAT=rng.random((32,32,32)).astype('f')
def noise(p):
    i=np.floor(p).astype(int);f=p-i;f=f*f*(3-2*f);o=0
    for c in range(8):
        b=[(c>>k)&1 for k in range(3)];w=np.prod([f[:,k] if b[k] else 1-f[:,k] for k in range(3)],0);o=o+w*LAT[tuple(((i[:,k]+b[k])%32) for k in range(3))]
    return o*2-1
def u(v):return v/np.maximum(np.linalg.norm(v,axis=-1,keepdims=True),1e-9)
# height correction, 'SCALE DROP': the figure is that much taller and stands DROP lower; measure with extent.py
TALL=tuple(map(float,(D/'stretch.txt').read_text().split())) if (D/'stretch.txt').exists() else (1,0)
RIM=float(os.getenv('RIM') or ((D/'rim.txt').read_text() if (D/'rim.txt').exists() else '.3'))   # darkness of the outline; measure with rims.py
def tones(key,pad=0,dirs=range(16)):
    """per direction: tone 0..1 and material number (-1 outside)"""
    m=build(joints(z,key));V=np.array(m.v,float);V[:,2]=V[:,2]*TALL[0]-TALL[1];names=sorted(set(m.m));F=[];T=[]
    for f,t in zip(m.f,m.m):
        for i in range(1,len(f)-1):F.append((f[0],f[i],f[i+1]));T.append(names.index(t))
    F=np.array(F,'i');T=np.array(T);N=np.cross(V[F[:,1]]-V[F[:,0]],V[F[:,2]]-V[F[:,0]]);S=np.zeros_like(V)
    for k in range(3):np.add.at(S,F[:,k],N)
    S=u(S);N=u(N);X=np.array(m.t,float);dk=np.array(m.d,float);kind=np.array([KIND.get(n,'cloth') for n in names]);W=(110+2*pad)*Q;out=[]
    for d in dirs:
        a=d*pi/8;M=np.array([[cos(a),sin(a),0],[-sin(a),cos(a),0],[0,0,1]]);v=V@M.T;x,y,h=v.T
        P=np.ascontiguousarray(np.stack([(x+55+pad+cam[1])*Q,(-y*.573576-h*.819152+85+pad+cam[2])*Q,-y*.819152+h*.573576],1),'f')
        dep=np.full(W*W,-1e4,'f');fc=np.full(W*W,-1,'i');ba=np.zeros((W*W,2),'f');G(W,len(F),*[q.ctypes.data for q in (P,F,dep,fc,ba)])
        ins=np.flatnonzero(fc>=0);yy,xx=np.divmod(ins,W);y0,y1,x0,x1=max(yy.min()-8,0),yy.max()+9,max(xx.min()-8,0),xx.max()+9
        f=fc[ins];w=np.c_[1-ba[ins].sum(1),ba[ins]][...,None];mix=lambda q:(q[F[f]]*w).sum(1)
        t=T[f];K=kind[t];n=u(.6*u(mix(S))+.4*N[f])@M.T;n[(n@np.array([0,-.819152,.573576]))<0]*=-1;c=mix(X);sh=mix(dk[:,None])[:,0]
        is_=lambda *q:np.isin(K,q)
        l=np.clip(n@u(np.array([-.63,-.74,1.14])),0,1);r=np.clip(n@u(np.array([-.36,-1.42,1.58])),0,1)
        k=.18+.72*l
        if hasattr(colors, "shade"):
            k=colors.shade(l,n,sh)
            if hasattr(colors, "surface"):
                k=colors.surface(k,l,r,n,c,K,noise)
        else:
            # folds: long across the part's axis slowly, round it quickly; the skin and prints stay calm
            fold=noise(c*[.62,.62,.13])+.55*noise(c*[1.3,1.3,.3]+7);big=noise(c*[.3,.3,.22]+5);dirt=noise(c*.8+3)+.6*noise(c*2.1);crease=noise(c*[.25,.25,.8]+11)
            e=is_('cloth');k[e]=.12+.70*l[e]+.30*fold[e]+.22*crease[e]+.24*big[e]
            e=is_('leather');k[e]+=.16*dirt[e]
            e=is_('metal');k[e]=.05+.36*l[e]+1.1*r[e]**14+.26*dirt[e]+.48*big[e]-.34*np.clip((np.abs((c[e,2]/4.6+.35*big[e])%1-.5)-.36)*12,0,1)
            e=is_('mail');k[e]=.05+.5*l[e]+.6*r[e]**6+.3*dirt[e]+.45*big[e]
            # chain mail: staggered rows of links, each a glint above its own dark gap, on a coat that is nearly black in shade
            e=is_('rings');g=c[e]/1.15;row=np.floor(g[:,2]);q=.5+.5*np.cos(np.pi*(g[:,0]+row))*np.cos(np.pi*g[:,1]);k[e]=.02+.42*l[e]+(.25+.45*l[e])*(q-.5)*1.5*(.8+.5*noise(g+row[:,None]*3.7))+.14*big[e]
            # finer mail for small wide coats: the links show as uneven glitter, not as a board
            e=is_('links');g=c[e]/.8;row=np.floor(g[:,2]);q=.5+.5*np.cos(np.pi*(g[:,0]+row))*np.cos(np.pi*g[:,1]);k[e]=.02+.45*l[e]+(.2+.35*l[e])*(q-.5)+.34*noise(c[e]*1.25+3)+.22*noise(c[e]*.55+8)
            e=is_('fairhair');k[e]=.08+.72*l[e]+.30*noise(c[e]*[1.6,1.6,.35])+.12*fold[e]       # pale hair: fine strands, no dark blots
            e=is_('board');k[e]=.06+1.15*l[e]+.10*dirt[e]                                       # painted shield: turns dark away from the light
            e=is_('metal2','print');k[e]=.3+.5*l[e]+.22*dirt[e]+.2*big[e]
            e=is_('blade');k[e]=.45+.4*l[e]+.12*dirt[e]
            e=is_('hair');k[e]=.1+.45*l[e]+.5*noise(c[e]*[1.5,1.5,.3])+.45*noise(c[e]*[.5,.5,.45]+9)
            k-=sh*.8
        # crevices: how far a pixel lies behind what surrounds it
        Z=np.zeros(W*W,'f');Z[ins]=dep[ins];Z=Z.reshape(W,W)[y0:y1,x0:x1];A=(fc>=0).reshape(W,W)[y0:y1,x0:x1];af=A.astype('f');occ=0
        if hasattr(colors, 'contact_shade'):
            occ,jump=colors.contact_shade(Z,A,Q)
        else:
            for s,g in ((1.*Q,.16),(2.6*Q,.075)):occ=occ+g*np.clip(blur(Z*af,s)/np.maximum(blur(af,s),1e-3)-Z,0,5)
            jump=np.clip((maximum_filter(np.where(A,Z,-1e4),2*int(.65*Q)+1)-Z-2.2)/2,0,1)   # something nearer right beside: its dark edge
        I=np.zeros(A.shape,'f');I[yy-y0,xx-x0]=k;TT=np.full(A.shape,-1);TT[yy-y0,xx-x0]=t
        rim=np.clip(1.15-edt(np.pad(A,1))[1:-1,1:-1]/Q,0,1);gx,gy=np.meshgrid(np.arange(A.shape[1])+x0,np.arange(A.shape[0])+y0)
        rag=.75+.5*LAT[(gy//Q)%32,(gx//Q)%32,d]
        thin=np.isin(TT,np.flatnonzero(kind=='blade'))
        tag=(maximum_filter(TT,3)!=minimum_filter(np.where(A,TT,99),3))&A
        pr=np.isin(TT,np.flatnonzero((kind=='print')|(kind=='board')));I=I-occ*np.where(pr,.4,1)-np.where(pr,.2,.6)*jump-np.where(thin,.12,np.where(pr,.36*RIM,RIM))*rim*rag-np.where(pr,.02,.14)*tag;out.append((I,TT,y0,x0))
    return out,names,W
def ramp(n):
    q=np.array(C[n],float);x=np.linspace(0,1,33)[:,None];return q[0]+np.minimum(2*x,1)*(q[1]-q[0])+np.maximum(2*x-1,0)*(q[2]-q[1])
def calibrate(keys):
    with contextlib.redirect_stdout(io.StringIO()):from look import byid,B
    mine={};his={}
    with get_context('fork').Pool(int(os.getenv('JOBS',3))) as P:got=P.map(tones,keys)
    for key,(L,names,W) in zip(keys,got):
        a,k=map(int,key.split('_'))
        for d,(I,T,y0,x0) in enumerate(L):
            fr=byid[a][d]['frames'][k];w,h,px=B.decode(fr[0]);o=np.frombuffer(px,np.uint8).reshape(h,w,4);full=np.full((W,W),-1);val=np.zeros((W,W));full[y0:y0+I.shape[0],x0:x0+I.shape[1]]=T;val[y0:y0+I.shape[0],x0:x0+I.shape[1]]=I
            org=np.zeros((110,110,4),np.uint8);X,Y=fr[2]-95,fr[3]-65
            for yy in range(max(0,-Y),min(h,110-Y)):
                s=slice(max(0,-X),min(w,110-X));org[yy+Y,s.start+X:s.stop+X]=o[yy,s]
            c=full.reshape(110,Q,110,Q).transpose(0,2,1,3).reshape(110,110,-1);vv=val.reshape(110,Q,110,Q).transpose(0,2,1,3).reshape(110,110,-1)
            for i,n in enumerate(names):
                e=c==i;s=e.sum(-1);g=s>=8
                if not g.any():continue
                mine.setdefault(n,[]).append((vv*e).sum(-1)[g]/s[g]);g&=org[...,3]>200;his.setdefault(n,[]).append(org[g][:,:3])
    lut={}
    for n in mine:
        m=np.concatenate(mine[n]);o=np.concatenate(his[n]).astype(float);ref=u(np.array(C[n][1],float));lum=o@[.3,.59,.11];hue=(u(o)*ref).sum(1)
        if KIND.get(n)=='hair' and np.array(C['hair'][1])@[.3,.59,.11]<40:ok=lum<(72 if n!='lock' else 105);o,hue,lum=o[ok],hue[ok],lum[ok]
        o=o[(hue>(.975 if KIND.get(n)=='print' else .95 if KIND.get(n)=='board' else .93 if KIND.get(n) not in('metal','mail','rings','links') else .965))|((lum<26)&(KIND.get(n)!='print'))];qs=np.linspace(0,1,33);col=ramp(n)
        if len(o)>250 and KIND.get(n) not in ('flat','blade'):
            o=o[np.argsort(o@[.3,.59,.11])];b=np.linspace(0,len(o),34).astype(int);col=np.array([o[i:max(j,i+1)].mean(0) for i,j in zip(b[:-1],b[1:])]);col=blur(col,(1,0),mode='nearest')
        lut[n+'_k']=np.maximum.accumulate(np.quantile(m,qs)+qs*1e-5);lut[n+'_c']=col;print(n,len(m),len(o),col[[0,8,16,24,32]].astype(int).tolist())
    np.savez(D/'tones.npz',**lut)
def room(key):
    "30 when a weapon reaches out of the usual picture"
    v=np.array(build(joints(z,key)).v);r=np.hypot(v[:,0],v[:,1]).max();return 30 if r+abs(cam[1])>54 or (v[:,2]*.819152+r*.573576-cam[2]).max()>84 or r*.573576+cam[2]+max(0,-v[:,2].min())>24 else 0
def paint(key,path,pad=0):
    lut={} if hasattr(colors, 'shade') else np.load(D/'tones.npz');L,names,W=tones(key,pad);sheet=np.zeros((4*W,4*W,4),np.uint8)
    for d,(I,T,y0,x0) in enumerate(L):
        c=np.zeros((*I.shape,4))
        for i,n in enumerate(names):
            e=T==i
            if not e.any():continue
            if n+'_k' in lut:
                for j in range(3):c[e,j]=np.interp(I[e],lut[n+'_k'],lut[n+'_c'][:,j])
            else:
                q=ramp(n)
                for j in range(3):c[e,j]=np.interp(I[e],np.linspace(0,1,33),q[:,j])
            c[e,3]=255
        Y,X=d//4*W+y0,d%4*W+x0;sheet[Y:Y+I.shape[0],X:X+I.shape[1]]=c.clip(0,255)
    Image.fromarray(sheet).save(path,compress_level=2)
def one(key):
    if os.getenv('SKIP') and (D/'out3'/f'{key}.png').exists():return
    t=time.time();q=D/'out3'/f'{key}.png';paint(key,q.with_suffix('.tmp.png'),room(key));q.with_suffix('.tmp.png').replace(q);print(key,round(time.time()-t,1),flush=True)
if __name__=='__main__':
    if sys.argv[2]=='calibrate':
        ks=sorted(k for k in z if k not in('cam','names'));keep=[k for k in ks if int(k.split('_')[0]) in (0,3,5,10,52)] or ks;calibrate(keep[::max(1,len(keep)//9)])
    else:
        (D/'out3').mkdir(exist_ok=True)
        with get_context('fork').Pool(int(os.getenv('JOBS',3))) as P:P.map(one,sys.argv[2:],1)
