"""arms.py FOLDER KEY...: finds arms and head again by colour with the figure's own arms, elbows out and hands on hips included.
SEED=KEY,KEY also tries the whole poses of the same movement and of those keys. Legs, trunk and gear stay. Writes FOLDER/arms/KEY.npz; `arms.py FOLDER merge` keeps the better ones (poses_arms.npz = the file before). JOBS=n"""
import sys,os,time;from pathlib import Path
H=Path(__file__).resolve().parent;args=sys.argv[2:];sys.argv=sys.argv[:2];sys.path.insert(0,str(H))
import refit as Q,numpy as np
from multiprocessing import get_context
p=Q.p;D=Q.D;z=Q.z;ix=Q.ix;unit=Q.unit;cam=Q.cam;DIRS=[0,3,5,7,8,9,11,13];LUT=dict(np.load(D/'tones.npz'));MEAN={}
def color(t):
    if t not in MEAN:MEAN[t]=(LUT[t+'_c'][10:26].mean(0) if t+'_c' in LUT else p.ramp(t)[16])
    return MEAN[t]
class Fig:
    """the real mesh of one pose; tries only swing the arms' pieces and shift the head (model.py marks them in m.at)"""
    def __init__(s,v,tg):
        s.v0=v;s.tg=tg;m=p.build({n:v[i] for n,i in ix.items()});s.V=np.array(m.v,float);F=[];C=[];s.fl=FLAIL and 'flail' in m.at;cut=m.at['flail'] if s.fl else 1<<30
        for f,t in zip(m.f,m.m):
            if min(f)>=cut:continue            # a stand-in for the flail follows every try
            c=color(t)
            for i in range(1,len(f)-1):F.append((f[0],f[i],f[i+1]));C.append(c)
        if s.fl:
            s.V=s.V[:cut];s.side='R' if v[ix['gear']][0] else 'L'
            for k,t in enumerate(('wood','chain','metal')):
                b=cut+6*k
                for f in((0,2,4),(2,1,4),(1,3,4),(3,0,4),(2,0,5),(1,2,5),(3,1,5),(0,3,5)):F.append(tuple(b+q for q in f));C.append(color(t))
        s.F=np.array(F,'i');s.C=np.array(C,'f');s.at=m.at;o=sorted(m.at.values())+[len(s.V)];s.part={n:slice(a,o[o.index(a)+1]) for n,a in m.at.items()}
    def __call__(s,v):
        V=s.V.copy();g=lambda w,n:w[ix[n]]
        for q in 'LR':
            for n,a,b in(('up','sh','el'),('lo','el','wr'),('ha','wr','ha')):
                e=s.part[n+q];M=Q.rot(unit(g(s.v0,b+q)-g(s.v0,a+q))[None],unit(g(v,b+q)-g(v,a+q))[None])[0];V[e]=g(v,a+q)+(s.V[e]-g(s.v0,a+q))@M.T
        V[s.part['head']]+=g(v,'head')-g(s.v0,'head')
        if s.fl:
            e,b=g(v,'end'),g(v,'ball');h=(g(v,'wr'+s.side)+g(v,'ha'+s.side))/2;out=[V]
            for A,Z,w in((h-unit(e-h)*6,e,.75),(e,b,.35),(b-[0,0,3],b+[0,0,3],2.6)):
                d=unit(Z-A);i=unit(np.cross(d,[.3,.5,.81]));j=np.cross(d,i);M=(A+Z)/2;out.append(np.array([A,Z,M+i*w,M-i*w,M+j*w,M-j*w]) if w>1 else np.array([A+i*w,Z+i*w,A-i*w,Z-i*w,(A+Z)/2+j*w,(A+Z)/2-j*w]))
            V=np.concatenate(out)
        X=np.empty((1,len(DIRS),len(V),3),'f')
        for i,d in enumerate(DIRS):
            c,k=np.cos(d*np.pi/8),np.sin(d*np.pi/8);x=V[:,0]*c+V[:,1]*k;y=-V[:,0]*k+V[:,1]*c;h=V[:,2]
            X[0,i,:,0]=(x+55+cam[1])*2;X[0,i,:,1]=(-y*.573576-h*.819152+85+cam[2])*2;X[0,i,:,2]=-y*.819152+h*.573576
        o=np.empty((1,len(DIRS)),'f');Q.cost(1,len(DIRS),len(V),len(s.F),*[a.ctypes.data for a in (X,s.F,s.C,s.tg[0],s.tg[1],o)]);return float(o.mean())
L={s:[np.linalg.norm(Q.r[a+s]-Q.r[b+s]) for a,b in (('sh','el'),('el','wr'),('wr','ha'))] for s in 'LR'}
FLAIL='ball' in ix
if FLAIL:
    _a=np.array([z[k] for k in z if k[0].isdigit() and z[k][ix['gear']][2]],float);CHAIN=float(np.median(np.linalg.norm(_a[:,ix['ball']]-_a[:,ix['end']],axis=1)));STICK=float(np.median([np.linalg.norm(w[ix['end']]-(w[ix['wr'+('R' if w[ix['gear']][0] else 'L')]]+w[ix['ha'+('R' if w[ix['gear']][0] else 'L')]])/2) for w in _a]))
def put(v,q):
    """q: turns of (elL,wrL,elR,wrR) as free directions, then the head's shift"""
    v=v.copy()
    for i,s in enumerate('LR'):
        sh=v[ix['sh'+s]];e=sh+unit(q[2*i])*L[s][0];w=e+unit(q[2*i+1])*L[s][1];v[ix['el'+s]]=e;v[ix['wr'+s]]=w;v[ix['ha'+s]]=w+unit(q[2*i+1])*L[s][2]
    v[ix['head']]=v[ix['head']]+q[4]*2
    if len(q)>5:
        s='R' if v[ix['gear']][0] else 'L';h=(v[ix['wr'+s]]+v[ix['ha'+s]])/2;v[ix['end']]=h+unit(q[5])*STICK;v[ix['ball']]=v[ix['end']]+unit(q[6])*CHAIN
    return v
def dirs(v):
    q=np.array([unit(v[ix[a+s]]-v[ix[b+s]]) for s in 'LR' for a,b in (('el','sh'),('wr','el'))]+[np.zeros(3)])
    if FLAIL and v[ix['gear']][2]:
        s='R' if v[ix['gear']][0] else 'L';h=(v[ix['wr'+s]]+v[ix['ha'+s]])/2;q=np.concatenate([q,[unit(v[ix['end']]-h),unit(v[ix['ball']]-v[ix['end']])]])
    return q
def ball(key):
    """where the flail's white ball is: its spot in each of the 16 original views, joined to one point in space; None when too few agree"""
    from scipy.ndimage import label
    a,k=map(int,key.split('_'));A=[];b=[]
    for d in range(16):
        o=Q.J.org(Q.J.byid[a][d]['frames'][k]).astype(float);rgb=o[...,:3];w=(rgb.min(-1)>135)&(rgb.max(-1)-rgb.min(-1)<45)&(o[...,3]>.5);l,n=label(w,np.ones((3,3)))
        if not n:continue
        c=np.bincount(l.ravel())[1:];i=c.argmax()+1
        if c[i-1]<6:continue
        yy,xx=np.nonzero(l==i);c_,s_=np.cos(d*np.pi/8),np.sin(d*np.pi/8);A.append([[c_,s_,0],[.573576*s_,-.573576*c_,-.819152]]);b.append([xx.mean()+.5-55-cam[1],yy.mean()+.5-85-cam[2]])
    if len(A)<4:return None
    A=np.array(A);b=np.array(b);best=(0,None)
    for i in range(len(A)):
        for j in range(i):
            x=np.linalg.lstsq(A[[i,j]].reshape(-1,3),b[[i,j]].ravel(),rcond=None)[0];ok=np.linalg.norm(A@x-b,axis=1)<2.5
            if ok.sum()>best[0]:best=(ok.sum(),np.linalg.lstsq(A[ok].reshape(-1,3),b[ok].ravel(),rcond=None)[0])
    return best[1] if best[0]>=5 else None
def pen(v):
    P={n:v[i][None] for n,i in ix.items()};x=P['shR']-P['shL'];up=P['chest']-P['pelvis'];bf=unit(np.cross(up,x));c=0
    if FLAIL and v[ix['gear']][2]:
        r=P['end']-P['pelvis'];t=np.clip((r*up).sum(-1)/(up*up).sum(-1),0,1.2);c+=.012*np.clip(8-np.linalg.norm(r-t[:,None]*up,axis=-1),0,9)[0]
    for s in 'LR':
        c+=.006*np.clip(-((P['el'+s]-P['sh'+s])*bf).sum(-1)-6,0,9)[0]
        a,b=P['el'+s]-P['sh'+s],P['wr'+s]-P['el'+s];c+=.004*np.clip(-(b*bf).sum(-1)-1,0,9)[0]
        for n in('wr','ha'):
            r=P[n+s]-P['pelvis'];t=np.clip((r*up).sum(-1)/(up*up).sum(-1),0,1);c+=.012*np.clip(5-np.linalg.norm(r-t[:,None]*up,axis=-1),0,9)[0]
    return c
def one(key):
    t0=time.time();rng=np.random.default_rng(1);v0=z[key].astype(float);tg=Q.target(key,DIRS);F=Fig(v0,tg);old=F(v0)
    if os.getenv('SEED'):               # a neighbour's whole pose may suit this picture better than its own
        an=key.split('_')[0];C=[k for k in z if k[0].isdigit() and k!=key and (k.split('_')[0]==an or k in os.environ['SEED'].split(','))]
        for k in C:
            v=z[k].astype(float)
            if FLAIL:                    # the flail stays in the hand of this picture
                if not z[key][ix['gear']][2] or not v[ix['gear']][2]:continue
                v[ix['gear']]=z[key][ix['gear']];g_='R' if v[ix['gear']][0] else 'L';h_=(v[ix['wr'+g_]]+v[ix['ha'+g_]])/2;own=z[key].astype(float);e_=own[ix['end']]-(own[ix['wr'+g_]]+own[ix['ha'+g_]])/2;v[ix['end']]=h_+unit(e_)*STICK;v[ix['ball']]=v[ix['end']]+own[ix['ball']]-own[ix['end']]
            G=Fig(v,tg);c=G(v)+pen(v)
            if c<F(v0)+pen(v0)-.008:F,v0=G,v
    q0=dirs(v0);f=lambda q:F(put(v0,q))+pen(put(v0,q))+.002*(q[4]**2).sum();best=(f(q0),q0)
    if FLAIL and len(q0)>5:
        T=ball(key);print(key,'ball',None if T is None else T.round(1),v0[ix['ball']].round(1),flush=True)
        if T is not None:f0=f;f=lambda q:f0(q)+.012*min(np.linalg.norm(put(v0,q)[ix['ball']]-T),12);best=(f(q0),q0)
    x=unit(v0[ix['shR']]-v0[ix['shL']]);u=unit(v0[ix['chest']]-v0[ix['pelvis']]);y=np.cross(u,x)
    for rnd in range(2):
        for i,sg in((1,1),(0,-1)):
            c=[]
            hip=[(sg*.8*x-.6*u-.1*y,-sg*.8*x-.4*u+.45*y),(sg*.9*x-.3*u-.2*y,-sg*.7*x-.6*u+.3*y)]
            for a,b in hip+[(rng.standard_normal(3),rng.standard_normal(3)) for _ in range(60)]:
                q=best[1].copy();q[2*i],q[2*i+1]=unit(a),unit(b);c.append((f(q),q))
            for s0 in [best]+sorted(c,key=lambda t:t[0])[:2]:
                b=s0;sd=.35
                for g in range(70):
                    q=b[1].copy();q[2*i:2*i+2]+=rng.standard_normal((2,3))*sd;val=f(q)
                    if val<b[0]:b=(val,q);sd=min(sd*1.25,.5)
                    else:sd=max(sd*.95,.04)
                    q=b[1]
                if b[0]<best[0]:best=b
        if len(q0)>5:                   # the flail: many directions for stick and chain, then finer
            c=[best]
            for _ in range(70):q=best[1].copy();q[5],q[6]=unit(rng.standard_normal(3)),unit(rng.standard_normal(3));c.append((f(q),q))
            for b in sorted(c,key=lambda t:t[0])[:3]:
                for g in range(50):
                    q=b[1].copy();q[5:7]+=rng.standard_normal((2,3))*(.4 if g<25 else .12);val=f(q)
                    if val<b[0]:b=(val,q)
                if b[0]<best[0]:best=b
        for g in range(50):
            q=best[1].copy();q[4]+=rng.standard_normal(3)*.35;q[:4]+=rng.standard_normal((4,3))*.06;val=f(q)
            if val<best[0]:best=(val,q)
    v=put(v0,best[1]);new=Fig(v,tg)(v);np.savez(D/'arms'/f'{key}.npz',pose=v,old=old,new=new,full=best[0]);print(key,f'{old:.3f} -> {new:.3f} {time.time()-t0:.0f}s',flush=True)
if __name__=='__main__':
    (D/'arms').mkdir(exist_ok=True)
    if args[0]=='merge':
        if not(D/'poses_arms.npz').exists():np.savez(D/'poses_arms.npz',**z)
        n=0
        for f in (D/'arms').glob('*.npz'):
            q=np.load(f)
            if q['new']<q['old']-.004 or FLAIL and q['new']<q['old']+.015:z[f.stem]=q['pose'].astype(z[f.stem].dtype);n+=1
        np.savez(D/'poses.npz',**z);print(n,'poses changed')
    else:
        with get_context('fork').Pool(int(os.getenv('JOBS','4'))) as P:P.map(one,args,1)
