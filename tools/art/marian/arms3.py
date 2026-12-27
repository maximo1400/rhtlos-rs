"""arms3.py [ANIM_FRAME,..] : pictures whose weapon does not lie on its pixels. The weapon is looked for in space by itself (grip free, within reach of the shoulder), the arm is bent to the grip, all is fitted again; kept if better. Several may run at once."""
import fk;from fk import *
RES=W_/'res';MARK=W_/'tmp/arms3';MARK.mkdir(exist_ok=True)
keys=sys.argv[1].split(',') if len(sys.argv)>1 else [f.stem for v,f in sorted(((torch.load(f),f) for f in RES.glob('*.pt')),key=lambda q:-q[0][3]) if v[2] and v[3]>(.44 if v[2]=='sword' else .3)]
print(len(keys),flush=True)
FIG=.7
def dmap(p,fr,side):
    """Distance to pixels which the figure without this arm leaves unexplained."""
    p=p[None].clone();o=48 if side=='R' else 39;q=1 if side=='R' else -1;Rc=frame6(p[:,9:15])[0];p[0,o:o+3]=-q*Rc[:,0];p[0,o+3:o+6]=-Rc[:,2];p[0,o+6:o+9]=-Rc[:,2];J,F=joints(p);T,m,near,_=load(*fr);D=[]
    for d in range(16):
        with torch.no_grad(): A=image(p,J,F,torch.tensor([d]),near[d][None],.3,.5)[1][0,0]
        full=torch.zeros(GW*GW);full[near[d]]=A;on=m[d].reshape(GW,GW).numpy()>0;fig=full.reshape(GW,GW).numpy()>.6
        D.append(np.where(on&fig,FIG,np.minimum(edt(~(on&~fig)),5)))
    return T_(np.stack(D))
def search(p,fr,which,n=24000,seed=1):
    side='R' if which=='sword' or fk.HAND=='haR' else 'L';D=dmap(p,fr,side);J,F=joints(p[None]);sh=J[0,I['sh'+side]];L=SH['L'];reach=float(L['ua']+L['fa']+L['hd'])-.6;al=torch.arange(16);G=torch.Generator().manual_seed(seed)
    at=lambda c:(lambda X,Y,_:D[al[None,:,None],(Y+OY).long().clamp(0,GW-1),(X+OX).long().clamp(0,GW-1)])(*proj(c,al))
    def pts(W):
        g=sh+W[:,:3];u=un(W[:,3:6])
        if which=='sword': return g,u,g[:,None]+u[:,None]*(torch.linspace(0,1,10)*BLADE)[None,:,None],g[:,None]+u[:,None]*(BLADE+3)
        v=un(W[:,6:9]-u*dt(W[:,6:9],u)[:,None]);t=torch.linspace(-1,1,13);f=lambda t:g[:,None]+u[:,None]*(t*fk.BOW)[None,:,None]+v[:,None]*(t**2*fk.BEND)[None,:,None];return g,u,f(t),f(T_([-1.17,1.17]))
    def cost(W):
        o=[]
        for w in W.split(1500):
            g,u,c,e=pts(w);arm=sh+(g-sh)[:,None]*T_([.35,.6,.85])[None,:,None]
            o.append(at(c).mean((1,2))+.25*relu(1.6-at(e)).mean((1,2))+.3*at(arm).clamp(max=3).mean((1,2))+.05*relu(w[:,:3].norm(dim=1)-reach)**2+.02*relu(5-w[:,:3].norm(dim=1))**2+.02*relu(-c[...,2]).mean(1))
        return torch.cat(o)
    W=torch.randn(n,9,generator=G);W[:,:3]=un(W[:,:3])*(6+(reach-6)*torch.rand(n,1,generator=G)**.5);s=cost(W);k=s.argsort()[:60];W,s=W[k],s[k];sg=1.
    for _ in range(45):
        N_=torch.cat([W,W.repeat(8,1)+torch.randn(len(W)*8,9,generator=G)*sg*T_([2.]*3+[.25]*6)]);N_[:,3:6]=un(N_[:,3:6]);N_[:,6:9]=un(N_[:,6:9]);s=cost(N_)
        # keep different ones: the best of each small region
        k=s.argsort().tolist();ch=[]
        for j in k:
            if len(ch)>=40: break
            if sum((N_[j,:6]*T_([.15]*3+[1]*3)-N_[q,:6]*T_([.15]*3+[1]*3)).norm()<.5*(1 if sg>.3 else .6) for q in ch)<6: ch.append(j)
        W,s=N_[ch],s[ch];sg*=.92
    ch=[]
    for j in s.argsort().tolist():
        if all((W[j,:6]*T_([.15]*3+[1]*3)-W[q,:6]*T_([.15]*3+[1]*3)).norm()>.5 for q in ch): ch.append(j)
        if len(ch)==4: break
    return W[ch],s[ch],side
def bend(p,w,side,which):
    """Two poses with the hand at the grip: elbow low and elbow out."""
    L=SH['L'];Rc=frame6(p[None,9:15])[0];q=1 if side=='R' else -1;o=48 if side=='R' else 39;out=[];a,b=float(L['ua']),float(L['fa']+L['hd']);d=w[:3];r=float(d.norm().clamp(max=a+b-.05,min=abs(a-b)+.05));e=un(d);x=(a*a-b*b+r*r)/(2*r);h=max(a*a-x*x,0)**.5
    for pole in (T_([0,0,-1.])-.4*Rc[:,1],q*Rc[:,0]-.3*Rc[:,1]):
        n=un(pole-e*dt(pole,e));el=e*x+n*h;P=p.clone();P[o:o+3]=un(el);P[o+3:o+6]=P[o+6:o+9]=un(e*r-el);W=P[SL['wep']].clone();W[:3]=un(w[3:6])
        if which=='bow': W[3:6]=un(w[6:9])
        W[6]=0;P[SL['wep']]=W;out.append(P)
    return out
for key in keys:
    f=RES/f'{key}.pt'
    try: os.close(os.open(MARK/key,os.O_CREAT|os.O_EXCL))
    except FileExistsError: continue
    t0=time.time();p,l0,w,off0,i=torch.load(f);w=w[:3] if w[:3]=='bow' else w;tag=w+os.environ.get('RIGHT','') if w=='bow' else w;fk.HAND='haL';fr=tuple(map(int,key.split('_')));FIG=.7 if w=='sword' else 1.2;off0=find_weapon(p,fr,w)[1];old=score(p[None],fr).item()+.05*off0;fk.HAND='haR' if tag=='bowr' else 'haL';W,s,side=search(p,fr,w,n=int(os.environ.get('MANY','24000')));c=torch.stack([p]+[q for x in W for q in bend(p,x,side,w)]);fk.WEP=w
    e=quick(c,fr,n=200,tau=.7,gam=1.);k=[0]+(1+e[1:].argsort()[:5]).tolist();c,e=fit(c[k],fr,70,px=220,dk=4,lr=.8,tau=(.8,.5),gam=(1.3,.8));k=e.argsort()[:2];c,e=fit(c[k],fr,90,px=420,lr=.6,tau=(.7,.35),gam=(1.2,.6))
    fk.WEP='';offs=[find_weapon(q,fr,w)[1] for q in c];fk.WEP=w;j=min(range(len(c)),key=lambda j:e[j].item()+.05*offs[j]);new=e[j].item()+.05*offs[j]
    print(key,tag,'found',s[:3].numpy().round(2),'loss %.4f -> %.4f'%(l0,e[j]),'off %.2f -> %.2f'%(off0,offs[j]),'kept' if new<old else 'no better',round(time.time()-t0),flush=True)
    if new<old: torch.save((c[j],e[j].item(),tag,offs[j],i),RES/f'{key}.tmp');os.replace(RES/f'{key}.tmp',f)
    fk.WEP=''
print('done')
