"""refit.py FOLDER KEY...: finds poses again, by colour, with the figure's own body. Writes FOLDER/refit/KEY.npz; then `refit.py FOLDER merge` puts those
that score better into poses.npz (the old file is kept as poses_before.npz). Starts from the best of ALL known poses, not from a guess.
Keys of one animation are done in order and stay near each other. Run in the worktree with blender/bin/python; JOBS=n animations at a time."""
import sys,os,ctypes,time;from pathlib import Path
H=Path(__file__).resolve().parent;args=sys.argv[2:];sys.argv=sys.argv[:2];sys.path.insert(0,str(H))
import paint as p,judge as J;import numpy as np
from scipy.ndimage import uniform_filter
from multiprocessing import get_context
D=p.D;z=p.z;names=[str(n) for n in z['names']];ix={n:i for i,n in enumerate(names)};cam=z['cam'];unit=p.u
cost=ctypes.CDLL(str(H/'fitc.so')).cost;cost.argtypes=[ctypes.c_int]*4+[ctypes.c_void_p]*6
REST=os.getenv('REST','3_0');DIRS=[0,3,6,8,11,14]
FREE=['pelvis','chest','head']+[n+s for s in 'LR' for n in ('el','wr','kn','an','to')];HAS='swF' in ix
def rot(a,b):
    """least turn from unit a to unit b, batched"""
    v=np.cross(a,b);c=(a*b).sum(-1)[...,None,None];K=np.zeros((*v.shape[:-1],3,3));K[...,0,1],K[...,0,2],K[...,1,0],K[...,1,2],K[...,2,0],K[...,2,1]=-v[...,2],v[...,1],v[...,2],-v[...,0],-v[...,1],v[...,0]
    return np.eye(3)+K+K@K/np.maximum(1+c,.02)
def frame(x,zz):
    zz=unit(zz);y=unit(np.cross(zz,x));return np.stack([np.cross(y,zz),y,zz],-1)
r=dict(zip(names,z[REST].astype(float)));ln=lambda a,b:np.linalg.norm(r[a]-r[b])
class Body:
    """the mesh at rest, each corner tied to the nearest bone"""
    def __init__(s,armed):
        j=dict(r)
        if HAS:
            j['swF']=np.ones(3)*float(armed)
            if armed:j['swT']=j['haR']+26*unit(np.array([.2,.9,.3]))
        m=p.build(j);s.V=np.array(m.v,float);F=[];T=[]
        for f,t in zip(m.f,m.m):
            for i in range(1,len(f)-1):F.append((f[0],f[i],f[i+1]));T.append(t)
        s.F=np.array(F,'i');lut=np.load(D/'tones.npz');mean={n:(lut[n+'_c'][10:26].mean(0) if n+'_c' in lut else p.ramp(n)[16]) for n in set(T)};s.col=np.array([mean[t] for t in T],'f')
        s.bones=[('pelvis','chest'),('chest','head')]+[(a+q,b+q) for q in 'LR' for a,b in (('sh','el'),('el','wr'),('wr','ha'),('hi','kn'),('kn','an'),('an','to'))]
        d=[]
        for i,(a,b) in enumerate(s.bones):
            A,B=j[a],j[b];t=np.clip(((s.V-A)@(B-A))/((B-A)@(B-A)),0,1);d.append(np.linalg.norm(s.V-A-t[:,None]*(B-A),axis=1)-(5.5 if i==0 else 1.2 if i==1 else 0))
        s.w=np.argmin(d,0);s.j=j;tag=np.empty(len(s.V),object)
        for f,t in zip(m.f,m.m):
            for i in f:tag[i]=t
        for i,t in enumerate(tag):
            if t in('hair','skin','eye','lip','lock','beard','hood','helm','hat') and s.V[i,2]>j['chest'][2]-9 and np.linalg.norm(s.V[i]-j['head'])<13 and np.linalg.norm(s.V[i]-j['haR'])>4 and np.linalg.norm(s.V[i]-j['haL'])>4:s.w[i]=1
            if t in('scab','sheath'):s.w[i]=0
        s.blade=np.zeros(len(s.V),bool)
        if armed:
            A,B=j['haR'],j['swT'];t=((s.V-A)@(B-A))/((B-A)@(B-A));q=np.linalg.norm(s.V-A-t[:,None]*(B-A),axis=1);s.blade=(t>.06)&(q<4.2)&(s.w!=0)|(tag=='blade')
        s.R0=[frame(j['hiR']-j['hiL'],j['chest']-j['pelvis']),None]
    def pose(s,P):
        """P: dict name -> (n,3) of a legal pose; the bent mesh"""
        n=len(P['pelvis']);j=s.j;O=np.empty((n,len(s.V),3));G={}
        body=frame(P['hiR']-P['hiL'],P['chest']-P['pelvis']);ch=frame(P['shR']-P['shL'],P['chest']-P['pelvis'])
        rb=body@frame(j['hiR']-j['hiL'],j['chest']-j['pelvis']).T;rc=ch@frame(j['shR']-j['shL'],j['chest']-j['pelvis']).T
        e=s.w==0;h=np.clip((s.V[e]-j['pelvis'])@unit(j['chest']-j['pelvis'])/ln('chest','pelvis'),0,1)[:,None]
        lo=(s.V[e]-j['pelvis'])@rb.transpose(0,2,1);hi=(s.V[e]-j['pelvis'])@rc.transpose(0,2,1);O[:,e]=P['pelvis'][:,None]+lo*(1-h)+hi*h
        f0=unit(j['face']) if 'face' in j else unit(r['toL']+r['toR']-r['anL']-r['anR']);hd=lambda f,up:frame(np.cross(f,up),up)
        rh=hd(P['face'],P['head']-P['chest'])@hd(f0,j['head']-j['chest']).T;e=s.w==1;O[:,e]=P['head'][:,None]+(s.V[e]-j['head'])@rh.transpose(0,2,1)
        for i,(a,b) in enumerate(s.bones[2:],2):
            up=G.get(a,rc if a[:2]=='sh' else rb);d0=unit(j[b]-j[a]);m=rot(np.einsum('nij,j->ni',up,d0),unit(P[b]-P[a]))@up;G[b]=m
            e=(s.w==i)&~s.blade;O[:,e]=P[a][:,None]+(s.V[e]-j[a])@m.transpose(0,2,1)
        if s.blade.any():
            m=rot(np.broadcast_to(unit(j['swT']-j['haR']),(n,3)),unit(P['swT']-P['haR']));O[:,s.blade]=P['haR'][:,None]+(s.V[s.blade]-j['haR'])@m.transpose(0,2,1)
        return O
def legal(q):
    """free points (n,k,3) -> joints with the figure's own lengths"""
    g=lambda n:q[:,FREE_[n]];P={'pelvis':g('pelvis')};d=unit(g('chest')-g('pelvis'));P['chest']=P['pelvis']+d*ln('chest','pelvis')
    P['head']=P['chest']+unit(g('head')-g('chest'))*ln('head','chest');P['neck']=P['chest']+.46*(P['head']-P['chest'])
    for ax,a,c,seq in (('shx','sh','chest',('el','wr')),('hix','hi','pelvis',('kn','an','to'))):
        x=g(ax);x=unit(x-d*(x*d).sum(-1,keepdims=True)*(.7 if a=='sh' else 1));w=ln(a+'L',a+'R')/2
        for s,sg in (('L',-1),('R',1)):
            P[a+s]=P[c]+sg*w*x;o=a+s
            for n in seq:P[n+s]=P[o]+unit(g(n+s)-P[o])*ln(n+s,o);o=n+s
            if a=='sh':P['ha'+s]=P['wr'+s]+unit(P['wr'+s]-P['el'+s])*ln('ha'+s,'wr'+s)
    P['face']=unit(g('face'))
    if HAS:P['swT']=P['haR']+unit(g('sw'))*26
    return P
FREE_={n:i for i,n in enumerate(FREE+['shx','hix','face','sw'])}
def free(v):
    """stored pose -> free points"""
    j=dict(zip(names,v.astype(float)));q=np.array([j[n] for n in FREE]+[(j['shR']-j['shL'])*.6,(j['hiR']-j['hiL'])*1.3,(unit(j['face']) if 'face' in j and np.linalg.norm(j['face'])>.1 else unit(j['toL']+j['toR']-j['anL']-j['anR']))*8,(unit(j['swT']-j['haR'])*14 if HAS else np.array([0,14.,0]))]);return q
def penal(P):
    c=0
    for s in 'LR':
        kn,hi,an,to,el,sh,wr=[P[n+s] for n in('kn','hi','an','to','el','sh','wr')];leg=unit(an-hi);fw=unit(to-an);k=kn-(hi+an)/2;k=k-leg*(k*leg).sum(-1,keepdims=True);side=P['hiR']-P['hiL'];bf=unit(np.cross(P['chest']-P['pelvis'],side))
        c=c+.012*np.clip(-(k*(bf+.6*fw)).sum(-1),0,9)+.02*np.clip(1.6-an[:,2],0,9)+.02*np.clip(1-to[:,2],0,9)      # knees bend forward, feet above ground
        c=c+.004*np.clip(-((to-an)*bf).sum(-1),0,9)
        back=((el-sh)*bf).sum(-1);c=c+.006*np.clip(-back-7,0,9)
        for q in (wr,P['ha'+s]):         # hands outside the trunk
            t=np.clip(((q-P['pelvis'])*(P['chest']-P['pelvis'])).sum(-1)/ln('chest','pelvis')**2,0,1)[:,None];c=c+.008*np.clip(4.2-np.linalg.norm(q-P['pelvis']-t*(P['chest']-P['pelvis']),axis=-1),0,9)
    f=P['face'];bf=unit(np.cross(P['chest']-P['pelvis'],P['shR']-P['shL']));up=unit(P['chest']-P['pelvis']);c=c+.05*np.clip(.25-(f*bf).sum(-1),0,2)+.03*np.clip(.55-(unit(P['head']-P['chest'])*up).sum(-1),0,2)
    return c
def target(key,dirs):
    a,k=map(int,key.split('_'));o=[]
    for d in dirs:
        v=J.org(J.byid[a][d]['frames'][k]);o.append(np.dstack([uniform_filter(v[...,i]*v[...,3],3)/200 for i in range(3)]+[uniform_filter(v[...,3],3)]))
    o=np.ascontiguousarray(o,'f');return o,o[...,3].sum((1,2)).astype('f')
def score(body,P,tg,dirs,parts=False):
    V=body.pose(P);n=len(V);X=np.empty((n,len(dirs),V.shape[1],3),'f')
    for i,d in enumerate(dirs):
        c,s=np.cos(d*np.pi/8),np.sin(d*np.pi/8);x=V[...,0]*c+V[...,1]*s;y=-V[...,0]*s+V[...,1]*c;h=V[...,2]
        X[:,i,:,0]=(x+55+cam[1])*2;X[:,i,:,1]=(-y*.573576-h*.819152+85+cam[2])*2;X[:,i,:,2]=-y*.819152+h*.573576
    out=np.empty((n,len(dirs)),'f');cost(n,len(dirs),V.shape[1],len(body.F),*[a.ctypes.data for a in (X,body.F,body.col,tg[0],tg[1],out)]);return out if parts else out.mean(1)
def cma(f,x0,s0,gens,lam=22):
    n=len(x0);mu=lam//2;w=np.log(mu+.5)-np.log(np.arange(1,mu+1));w/=w.sum();me=1/(w**2).sum();cc=(4+me/n)/(n+4+2*me/n);cs=(me+2)/(n+me+5);c1=2/((n+1.3)**2+me);cm=min(1-c1,2*(me-2+1/me)/((n+2)**2+me));dm=1+cs+2*max(0,np.sqrt((me-1)/(n+1))-1)
    C=np.eye(n);pc=np.zeros(n);ps=np.zeros(n);x=x0.copy();s=s0;B=np.eye(n);dd=np.ones(n);chi=np.sqrt(n)*(1-1/(4*n));best=(1e9,x0)
    for g in range(gens):
        if g%4==0 and g:C=(C+C.T)/2;e,B=np.linalg.eigh(C);dd=np.sqrt(np.maximum(e,1e-9))
        Y=(RNG.standard_normal((lam,n))*dd)@B.T;v=f(x+s*Y);o=np.argsort(v)
        if v[o[0]]<best[0]:best=(v[o[0]],x+s*Y[o[0]])
        y=w@Y[o[:mu]];x=x+s*y;ps=(1-cs)*ps+np.sqrt(cs*(2-cs)*me)*(B@((B.T@y)/dd));h=np.linalg.norm(ps)/np.sqrt(1-(1-cs)**(2*g+2))/chi<1.4+2/(n+1);pc=(1-cc)*pc+h*np.sqrt(cc*(2-cc)*me)*y
        C=(1-c1-cm)*C+c1*np.outer(pc,pc)+cm*(Y[o[:mu]].T*w)@Y[o[:mu]];s*=np.exp(cs/dm*(np.linalg.norm(ps)/chi-1))
    return best
SD=np.array([1.]*3+[1.3,1.5,1.2,1.2,1.]*2+[1.,.8,1.3,2.]);SD=np.repeat(SD,3)
def group(keys):
    global RNG
    RNG=np.random.default_rng(1);prev=None;GEN=int(os.getenv('GENS','170'));lib=LIB
    for key in keys:
        t0=time.time();now=z[key];armed=HAS and now[ix['swF']][0]>.5;body=BODY[armed];tg=target(key,DIRS);S=lambda q,pen=True:(lambda P:score(body,P,tg,DIRS)+(penal(P) if pen else 0))(legal(q))
        old=float(S(free(now)[None],False)[0]);L=[free(z[k]) for k in lib]+([prev] if prev is not None else []);v=np.concatenate([S(np.array(L[i:i+16])) for i in range(0,len(L),16)])
        if prev is not None:v[-1]-=.03
        near=prev;f=lambda X:S(X.reshape(len(X),-1,3))+(0 if near is None else .0004*((X.reshape(len(X),-1,3)-near)**2).sum(-1).clip(0,60).mean(-1)*3)
        runs=[]
        for i in np.argsort(v)[:3]:runs.append(cma(lambda Y:f(L[i].ravel()+Y*SD),np.zeros(SD.size),.6,GEN//4)+(i,))
        b=min(runs,key=lambda q:q[0]);x0=L[b[2]].ravel()+b[1]*SD;q=x0.reshape(-1,3)
        for _ in range(2):                  # each limb tries many other places
            for a_,b_,o in (('elL','wrL','shL'),('elR','wrR','shR'),('knL','anL','hiL'),('knR','anR','hiR')):
                X=np.repeat(q[None],264,0);P=legal(q[None]);c=P[o][0];w=RNG.standard_normal((264,2,3));e=c+unit(w[:,0])*ln(a_,o);h=e+unit(w[:,1])*ln(b_,a_);X[1:,FREE_[a_]]=e[1:];X[1:,FREE_[b_]]=h[1:]
                if a_[0]=='k':X[:,FREE_['to'+a_[-1]]]+=X[:,FREE_[b_]]-q[FREE_[b_]]
                val=np.concatenate([f(X[i:i+22].reshape(-1,q.size)) for i in range(0,264,22)]);top=np.argsort(val)[:3];m=[a_,b_]+(['to'+a_[-1]] if a_[0]=='k' else []);mk=np.zeros(len(q),bool);mk[[FREE_[n] for n in m]]=True;mk=np.repeat(mk,3);rr=[]
                for i in {0,*top}:
                    base=X[i].ravel();full=lambda Y:base+(lambda Z:(Z.__setitem__((slice(None),mk),Y*2.2),Z)[1])(np.zeros((len(Y),q.size)));t_=cma(lambda Y:f(full(Y)),np.zeros(mk.sum()),.7,22,12);rr.append((t_[0],full(t_[1][None])[0]))
                q=min(rr,key=lambda v_:v_[0])[1].reshape(-1,3)
        x0=q.ravel();b2=cma(lambda Y:f(x0+Y*SD),np.zeros(SD.size),.45,GEN);q=(x0+b2[1]*SD).reshape(-1,3);prev=q
        P={k:v_[0] for k,v_ in legal(q[None]).items()};new=float(S(q[None],False)[0]);out=now.copy()
        for n_,v_ in P.items():
            if n_ in ix:out[ix[n_]]=v_
        if 'scA' in ix:
            m=frame(P['hiR']-P['hiL'],P['chest']-P['pelvis'])@frame(r['hiR']-r['hiL'],r['chest']-r['pelvis']).T
            for n_ in('scA','scB'):out[ix[n_]]=P['pelvis']+m@(r[n_]-r['pelvis'])
        np.savez(D/'refit'/f'{key}.npz',pose=out,old=old,new=new);print(key,f'old {old:.3f} seeds {np.sort(v)[:3].round(3).tolist()} -> {new:.3f}  {time.time()-t0:.0f}s',flush=True)
if __name__=='__main__':
    (D/'refit').mkdir(exist_ok=True)
    if args[0]=='merge':
        if not (D/'poses_before.npz').exists():np.savez(D/'poses_before.npz',**z)
        done=[]
        for f in sorted((D/'refit').glob('*.npz')):
            q=np.load(f)
            if q['new']<q['old']-.01:z[f.stem]=q['pose'].astype(z[f.stem].dtype);done.append(f.stem)
        np.savez(D/'poses.npz',**z);print(*done)
    else:
        BAD=set(args);LIB=[];seen=set()
        for a_,gs in J.byid.items():
            for i,f in enumerate(gs[0]['frames']):
                k=f'{a_}_{i}'
                if k in z and k not in BAD and f[0] not in seen:seen.add(f[0]);LIB.append(k)
        LIB=LIB[::2] if len(LIB)>260 else LIB
        BODY={a:Body(a) for a in ([False,True] if HAS else [False])};by={}
        for k in args:by.setdefault(k.split('_')[0],[]).append(k)
        with get_context('fork').Pool(int(os.getenv('JOBS','2'))) as P:P.map(group,[sorted(v,key=lambda k:int(k.split('_')[1])) for v in by.values()],1)
