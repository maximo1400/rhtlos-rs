"""fitwhole.py FOLDER KEY...: finds poses by colour with the whole figure (gown and all) rebuilt at every try. FOLDER needs a rest pose 3_0 in poses.npz.
SEEDS=FOLDER,FOLDER: other figures whose poses of the same movement are starts. Writes FOLDER/fits/KEY.npy (joints); JOBS=n"""
import sys,os,time;from pathlib import Path
H=Path(__file__).resolve().parent;args=sys.argv[2:];sys.argv=sys.argv[:2];sys.path.insert(0,str(H))
import refit as Q,numpy as np
from multiprocessing import get_context
import model as M_
p,D,z,unit,cam=Q.p,Q.D,Q.z,Q.unit,Q.cam;N=Q.names;rest=z['3_0'].astype(float);LUT=dict(np.load(D/'tones.npz'));MEAN={}
_cr=np.cross
def _cross(a,b,*k,**w):
    if k or w or np.ndim(a)!=1 or np.ndim(b)!=1:return _cr(a,b,*k,**w)
    a0,a1,a2=a;b0,b1,b2=b;return np.array((a1*b2-a2*b1,a2*b0-a0*b2,a0*b1-a1*b0))
np.cross=_cross;M_.unit=lambda v:v/max(float(np.sqrt(v@v)),1e-9)
K=10;ANG=np.arange(K)*2*np.pi/K;C_,S_=np.cos(ANG)[:,None]*1.02,np.sin(ANG)[:,None]*1.02
def _loft(s,mat,rings,sides=20,closed=True,shape=None,dark=None,length=None,move=None,paint=None):
    n0=len(s.v);s.k+=1;n=len(rings);m=min(K,max(6,sides)) if sides<9 else K;step=1
    for i,(q,x,y) in enumerate(rings):
        v=q+x*C_+y*S_
        if move:v=v+np.array([np.zeros(3)+move(i,a) for a in ANG])
        s.v.extend(v)
    for i in range(1,n):
        b=n0+i*K
        for j in range(K):l,r=b+j,b+(j+1)%K;s.f.append((l-K,r-K,r,l))
    s.m.extend([mat]*(K*(n-1)))
    if closed:s.f.append(tuple(range(n0,n0+K)));s.f.append(tuple(range(n0+K*(n-1),n0+K*n)));s.m.extend([mat]*2)
    e=len(s.v)-len(s.t);s.t.extend([(0.,0.,0.)]*e);s.d.extend([0.]*e);s.w.extend([s.line]*e)
M_.Mesh.loft=_loft
def color(t):
    if t not in MEAN:MEAN[t]=(LUT[t+'_c'][10:26].mean(0) if t+'_c' in LUT else p.ramp(t)[16])
    return MEAN[t]
DIRS=[1,4,6,8,10,13]
def img(j,tg):
    m=M_.figure(j);V=np.array(m.v,float);F=[];C=[]
    for f,t in zip(m.f,m.m):
        c=color(t)
        for i in range(1,len(f)-1):F.append((f[0],f[i],f[i+1]));C.append(c)
    F=np.array(F,'i');C=np.array(C,'f');X=np.empty((1,len(DIRS),len(V),3),'f')
    for i,d in enumerate(DIRS):
        c,k=np.cos(d*np.pi/8),np.sin(d*np.pi/8);x=V[:,0]*c+V[:,1]*k;y=-V[:,0]*k+V[:,1]*c;h=V[:,2]
        X[0,i,:,0]=(x+55+cam[1])*2;X[0,i,:,1]=(-y*.573576-h*.819152+85+cam[2])*2;X[0,i,:,2]=-y*.819152+h*.573576
    o=np.empty((1,len(DIRS)),'f');Q.cost(1,len(DIRS),len(V),len(F),*[a.ctypes.data for a in (X,F,C,tg[0],tg[1],o)]);return float(o.mean())
def seeds(key):
    a,i=map(int,key.split('_'));out=[rest]+[z[k] for k in z if k[0].isdigit()][:3]
    for name in filter(None,os.getenv('SEEDS','').split(',')):
        f=np.load(H.parent/name/'poses.npz');n=[str(q) for q in f['names']];r3=dict(zip(n,f['3_0' if '3_0' in f else '0_0']))
        ks=[k for k in f.files if k[0].isdigit() and int(k.split('_')[0])==a]
        for k in ks:
            if len(ks)>10 and abs(int(k.split('_')[1])-i)>3:continue
            j=dict(zip(n,f[k].astype(float)));j.setdefault('face',np.array(j['chest'])*0);
            if np.linalg.norm(j['face'])<.1:j['face']=unit(np.cross(j['chest']-j['pelvis'],j['shR']-j['shL']))
            q=np.array([j[t] for t in N],float)*1.
            if not np.isfinite(q).all():continue
            q[[N.index(t) for t in N if t!='face']]*=np.clip(rest[N.index('chest'),2]/r3['chest'][2],.8,1.2);out.append(q)
    return np.array([Q.free(v) for v in out])
SD=np.array([.8]*3+[1.1,1.3,1.,1.,.6]*2+[1.,.8,1.3,.1]);SD=np.repeat(SD,3)
def run(key):
    path=D/os.getenv('FITS','fits')/(key+'.npy')
    if path.exists():return
    t0=time.time();Q.RNG=np.random.default_rng(7);tg=Q.target(key,DIRS);G=int(os.getenv('GENS','45'))
    def one(q):
        P=Q.legal(q[None]);return img({n:v[0] for n,v in P.items()},tg)+.35*float(np.ravel(Q.penal(P))[0])
    f=lambda X:np.array([one(x.reshape(-1,3)) for x in X]);S=seeds(key);T=[]
    for q in S:                               # each start also turned round
        T.append(q)
    v=f(np.array(T));o=np.argsort(v);best=T[o[0]]
    for th in np.arange(1,8)*np.pi/4:
        R=np.array([[np.cos(th),-np.sin(th),0],[np.sin(th),np.cos(th),0],[0,0,1]]);q=best@R.T;w=one(q)
        if w<v[o[0]]-.03:T.append(q);v=np.append(v,w)
    o=np.argsort(v);runs=[]
    for i in o[:2]:x0=T[i].ravel();b=Q.cma(lambda Y:f(x0+Y*SD),np.zeros(SD.size),.5,G,16);runs.append((b[0],x0+b[1]*SD))
    b=min(runs,key=lambda t:t[0]);q=b[1].reshape(-1,3);val=b[0]
    for s in 'LR':                            # arms tried in many other places
        X=np.repeat(q[None],70,0);P=Q.legal(q[None]);c=P['sh'+s][0];w=Q.RNG.standard_normal((69,2,3));e=c+unit(w[:,0])*8;X[1:,Q.FREE_['el'+s]]=e;X[1:,Q.FREE_['wr'+s]]=e+unit(w[:,1])*8;u=f(X);q=X[u.argmin()]
    x0=q.ravel();b=Q.cma(lambda Y:f(x0+Y*SD),np.zeros(SD.size),.3,G,16);q=(x0+b[1]*SD).reshape(-1,3) if b[0]<val else runs[0][1].reshape(-1,3) if runs[0][0]<=val else q
    if b[0]>=val:q=min(runs,key=lambda t:t[0])[1].reshape(-1,3)
    P=Q.legal(q[None]);np.save(path,np.array([P[n][0] for n in N]));print(key,round(float(v.min()),3),'->',round(min(float(b[0]),val),3),f'{time.time()-t0:.0f}s',flush=True)
if __name__=='__main__':
    (D/os.getenv('FITS','fits')).mkdir(exist_ok=True)
    with get_context('fork').Pool(int(os.getenv('JOBS','4'))) as P:P.map(run,args,1)
