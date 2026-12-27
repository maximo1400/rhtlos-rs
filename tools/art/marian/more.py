"""more.py [ANIM[:FRAME],..] [redo] : solves the pictures not solved yet, one file each in res/ (ANIM_FRAME.pt: pose, loss, weapon, how far off it lies). Several may run at once: each takes what nobody has taken."""
import fk;from fk import *
RES=W_/'res';RES.mkdir(exist_ok=True);done=torch.load(W_/'res.pt');cal=pad(torch.load(W_/'calib.pt'));t_=time.time()
_z=np.load('tools/art/robin/poses.npz');names=[str(v) for v in _z['names']]
SWORD=set(range(52,80))|{96}|set(range(101,110));BOWS=set(range(85,95))|set(range(110,118));AIR={34,35,36,118,120,127,135,217};SKIP={136}
ask=sys.argv[1] if len(sys.argv)>1 else '';redo='redo' in sys.argv;jobs=[];seen=set(done)
want=[tuple(map(int,(q.split(':')+['-1'])[:2])) for q in ask.split(',')] if ask else [(a,-1) for a in sorted(look.byid,key=lambda a:(not 40<=a<50,not 13<=a<19,a))]
for a,k_ in want:
    for k,f in enumerate(look.byid[a][8]['frames']):
        if a in SKIP or k_ not in(-1,k) or f[0] in seen: continue
        seen.add(f[0]);jobs.append((a,k,f[0]))
print(len(jobs),'pictures',flush=True)
def solved():
    o={}
    for f in RES.glob('*.pt'):
        try: o[tuple(map(int,f.stem.split('_')))]=torch.load(f)
        except Exception: pass
    return o
for a,k,i in jobs:
    f=RES/f'{a}_{k}.pt';lock=RES/f'{a}_{k}.lock'
    if f.exists() and not redo: continue
    try: os.close(os.open(lock,os.O_CREAT|os.O_EXCL))
    except FileExistsError: continue
    try:
        t0=time.time();fr=(a,k);w='sword' if a in SWORD else 'bow' if a in BOWS else '';fk.WEP='';fk.ARMW=1.;fk.FLOOR=0. if a in AIR else 1.
        old=solved();rob=[from_robin(names,_z[f'{a}_{q}']) for q in ({k}|{max(0,k-1),k+1}) if f'{a}_{q}' in _z.files and np.isfinite(_z[f'{a}_{q}'][:21]).all()]
        near=[v[0] for (b,q),v in old.items() if b==a or abs(b-a)<4];same=[old[a,q][0] for q in (k-1,k+1) if (a,q) in old]
        near=near[-20:]+[v[0] for (b,q),v in old.items() if b!=a][::max(1,len(old)//24)]
        c=torch.stack(rob+near+same+list(cal[:3])+[pad(v[0]) for v in list(done.values())[::9]])
        own=c[len(rob):];r=c[:len(rob)];c=own
        if rob: r=torch.cat([along(r),fly(r,(0,1.))]);c=torch.cat([settle(torch.cat([r,recentre(r,fr)])),own])
        nr=len(c)-len(own);c=torch.cat([c,recentre(own,fr)]);e=quick(c,fr,n=100);ch=[]
        if rob: ch=e[:nr].argsort()[:2].tolist()   # Robin's own picture is always tried
        o=e.argsort().tolist()
        for j in o:
            if all((c[j]-c[q])[:61].norm()>.5 or (c[j]-c[q])[61:].norm()>25 for q in ch): ch.append(j)
            if len(ch)>=4: break
        c=c[ch]
        if same: c=torch.cat([c,same[0][None]])
        c,e=fit(c,fr,80,px=150,dk=4,lr=1.3);b=c[e.argsort()[:1]]
        # each arm held otherwise
        gen=torch.Generator().manual_seed(4);Rc=frame6(b[:,9:15])[0]
        for q,oo in ((-1.,39),(1.,48)):
            n=90;rr=lambda s:torch.randn(n,3,generator=gen)*s;u=un(rr(.9)+T_([[q*.4,0,-.4]]));v=un(rr(.9)+T_([[0,.6,0.]]));Q=b.repeat(n,1)
            for j,x in enumerate((u,v,v)): Q[:,oo+3*j:oo+3+3*j]=x@Rc.T
            z=quick(Q,fr,n=160,tau=.7,gam=1.);c,e=fit(torch.cat([b,Q[z.argsort()[:3]]]),fr,40,px=150,dk=4,lr=.9);b=c[e.argsort()[:1]]
        off=9.
        if w:
            q_,off=find_weapon(b[0],fr,w)
            if off<1.6:
                fk.WEP=w;b,_=fit(q_[None],fr,60,px=350,lr=.6,tau=(.7,.4),gam=(1.2,.7));fk.WEP='';q_,off=find_weapon(b[0],fr,w);b=q_[None];fk.WEP=w
        b,e=fit(b,fr,100,px=400,lr=.6,tau=(.7,.35),gam=(1.2,.6));tmp=RES/f'{a}_{k}.tmp{os.getpid()}'
        torch.save((b[0],e.item(),w if fk.WEP else '',off,i),tmp);os.replace(tmp,f);print(a,k,'%.4f'%e.item(),w if fk.WEP else ('no '+w if w else ''),round(off,2),round(time.time()-t0),flush=True)
    finally: lock.unlink(missing_ok=True)
print('done',round(time.time()-t_))
