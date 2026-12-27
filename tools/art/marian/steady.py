"""steady.py fit | choose : arms that jump from one picture to the next. fit: each picture is also fitted with the arms of its neighbours and of Robin (variants in alt/, several may run at once).
choose: of the variants that fit about equally well, those that move steadily; written to res/ and res2.pt (pictures 0-12)."""
import fk;from fk import *
RES=W_/'res';ALT=W_/'alt';ALT.mkdir(exist_ok=True);rz=np.load('tools/art/robin/poses.npz');rn=[str(v) for v in rz['names']]
P={};src={}
for i,v in torch.load(W_/'res.pt').items(): P[i]=pad(v[0]);src[i]=''
for f in RES.glob('*.pt'):
    v=torch.load(f)
    if v[4] not in P: P[v[4]]=v[0];src[v[4]]=v[2];
name={v:f.stem for f in RES.glob('*.pt') for v in [torch.load(f)[4]]};offs={torch.load(f)[4]:torch.load(f)[3] for f in RES.glob('*.pt')}
seq={a:[bank(a,k) for k in range(len(look.byid[a][8]['frames']))] for a in look.byid if a not in(134,136)}
AIR={34,35,36,118,120,127,135,217,219}
nb={i:set() for i in P};rob={}
for a,s in seq.items():
    for k,i in enumerate(s):
        for q in (k-1,k+1):
            if 0<=q<len(s) and s[q]!=i: nb[i].add((s[q],a,k,q))
        key=f'{a}_{k}'
        if key in rz.files and i not in rob and np.isfinite(rz[key][:21]).all(): rob[i]=from_robin(rn,rz[key])
def arms(p): R=frame6(p[None,9:15])[0];return p[39:57].reshape(6,3)@R
def put(p,A,which): R=frame6(p[None,9:15])[0];q=p.clone();v=(A@R.T);\
    [q.__setitem__(slice(39+9*s,48+9*s),v[3*s:3*s+3].reshape(-1)) for s in which];return q
hands=lambda p:(lambda J:J[[I['haL'],I['haR'],I['elL'],I['elR']]]-J[I['chest']])(joints(p[None])[0][0])
H={i:hands(p) for i,p in P.items()}
def allow(a,k,q):
    """How far Robin's hands move between the same two pictures."""
    x,y=f'{a}_{k}',f'{a}_{q}'
    if x in rz.files and y in rz.files:
        g=lambda key:T_(np.array([rz[key][rn.index(n)]-rz[key][rn.index('chest')] for n in ('haL','haR','elL','elR')]));d=(g(x)-g(y)).norm(dim=1)
        if torch.isfinite(d).all(): return d
    return torch.full((4,),3.)
AL={i:[(j,allow(a,k,q)) for j,a,k,q in nb[i] if j in P] for i in P}
jump=lambda hi,hj,al:relu((hi-hj).norm(dim=1)-3-1.3*al)*T_([1,1,.6,.6])
def joined(p):
    """Her forearms crossed, hands together low in front, as she stands in the manual."""
    J=joints(p[None])[0][0];R=frame6(p[None,9:15])[0];h=un(J[I['chest']]-J[I['pelvis']]);L=SH['L'];a,b=float(L['ua']),float(L['fa']+L['hd']);out=p.clone();m=J[I['pelvis']]+h*2.2+un(R[:,1]-h*dt(R[:,1],h))*6.8
    for s,q in ((0,-1),(1,1)):
        t=m-R[:,0]*q*.9+h*(.7 if s else -.3);d=t-J[I['shR' if s else 'shL']];r=float(d.norm().clamp(max=a+b-.05,min=2.));e=un(d);x=(a*a-b*b+r*r)/(2*r);y=max(a*a-x*x,0)**.5;n=q*R[:,0]*1.-R[:,1]*.55;n=un(n-e*dt(n,e));el=e*x+n*y;o=39+9*s;out[o:o+3]=un(el);out[o+3:o+6]=out[o+6:o+9]=un(e*r-el)
    return out
CALM={i for a in (0,1,2,3,4,5,8,9,11,12,122,125,126,133,137,138,189,238,251,282) if a in seq for i in seq[a]}
if sys.argv[1]=='fit':
    bad={i for i in P for j,al in AL[i] if jump(H[i],H[j],al).max()>2};todo=sorted(CALM&set(P))+sorted(bad-CALM);print(len(todo),'of',len(P),flush=True)
    for i in todo:
        f=ALT/f'{i}.pt'
        try: os.close(os.open(ALT/f'{i}.lock',os.O_CREAT|os.O_EXCL))
        except FileExistsError: continue
        if f.exists(): continue
        t0=time.time();a,k=next((a,k) for a,s in seq.items() for k,x in enumerate(s) if x==i);key=name.get(i);fr=tuple(map(int,key.split('_'))) if key else (a,k);fk.WEP=src[i][:3] if src[i][:3]=='bow' else src[i];fk.FLOOR=0. if fr[0] in AIR else 1.
        lock=1 if src[i]=='sword' and offs[i]<.5 else 0 if src[i][:3]=='bow' and offs[i]<.75 else None   # the hand that holds the weapon where it was found stays
        p=P[i];S=[p];A=[arms(P[j]) for j,_ in AL[i]][:6]+([arms(rob[i])] if i in rob else [])
        for v in A:
            for w in ((0,1),(0,),(1,)):
                w=[s for s in w if s!=lock]
                if w: S.append(put(p,v,w))
        calm=i in CALM and joints(p[None])[0][0][I['chest'],2]-joints(p[None])[0][0][I['pelvis'],2]>8
        if calm: S.insert(1,joined(p))
        c=torch.stack(S);e=quick(c,fr,n=200,tau=.7,gam=1.);ch=[0,1] if calm else [0]
        for j in (e[1:].argsort()+1).tolist():
            if all((c[j]-c[q])[39:57].norm()>.35 for q in ch): ch.append(j)
            if len(ch)==7: break
        c,e=fit(c[ch],fr,55,px=220,dk=4,lr=.7,tau=(.8,.4),gam=(1.2,.7),keep=c[ch],kw=.02);c=torch.cat([c,joined(c[1])[None]]) if calm else c;s=score(torch.cat([p[None],c]),fr)
        torch.save((torch.cat([p[None],c]),s,calm),str(f)+'.tmp');os.replace(str(f)+'.tmp',f);print(i,key,len(S),'%.4f'%s[0],(s[1:]-s[0]).numpy().round(4),round(time.time()-t0),flush=True)
    print('done')
else:
    C={i:torch.load(ALT/f'{i}.pt') if (ALT/f'{i}.pt').exists() else (P[i][None],torch.zeros(1)) for i in P};CJ={i for i,c in C.items() if len(c)>2 and c[2]};C={i:(c[0],c[1]-(torch.zeros(len(c[1])).index_fill(0,torch.tensor([2]),.008) if len(c)>2 and c[2] else 0)) for i,c in C.items()};Hs={i:[hands(p) for p in c[0]] for i,c in C.items()};LAM=float(os.environ.get('LAM','.0009'))
    sel={i:0 for i in P};S_={i:np.array(c[1]) for i,c in C.items()};X_={i:torch.stack(h) for i,h in Hs.items()};w=T_([1,1,.6,.6]);E={i:[(j,LAM*(relu((X_[i][:,None]-X_[j][None]).norm(dim=-1)-3-1.3*al)*w).sum(-1).numpy()) for j,al in AL[i]] for i in P}
    tot=lambda:sum(M[sel[i],sel[j]] for i in P for j,M in E[i])/2/LAM;print('jumps',round(tot()),end=' ')
    order=list(P);rng=np.random.default_rng(1);row=lambda i,no=None:S_[i]+sum((M[:,sel[j]] for j,M in E[i] if j!=no),0*S_[i])
    for it in range(40):
        rng.shuffle(order);ch=0
        for i in order:
            for j,M in E[i]:
                if len(S_[i])*len(S_[j])<2: continue
                T=row(i,j)[:,None]+row(j,i)[None]+sum(m+0 for q,m in E[i] if q==j)*2;o=(sel[i],sel[j]);b=np.unravel_index(T.argmin(),T.shape)
                if T[b]<T[o]-1e-7: sel[i],sel[j]=map(int,b);ch+=1
        if not ch: break
    print('->',round(tot()),'loss added %.4f a picture'%np.mean([(C[i][1][sel[i]]-C[i][1][0]).item() for i in P if len(C[i][0])>1]),sum(v>0 for v in sel.values()),'changed;',sum(v==2 for i,v in sel.items() if i in CJ),'joined')
    base=torch.load(W_/'res.pt')
    for i,k in sel.items():
        if not k: continue
        p=C[i][0][k].clone()
        if i in base: base[i]=(p,C[i][1][k].item())
        else: f=RES/f'{name[i]}.pt';v=torch.load(f);torch.save((p,C[i][1][k].item())+tuple(v[2:]),f)
    torch.save(base,W_/'res2.pt')
