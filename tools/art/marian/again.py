"""again.py ANIM_FRAME,.. : solves pictures again from many starts, also turned over and round; keeps the better."""
import fk;from fk import *
RES=W_/'res';_z2=np.load('tools/art/robin/poses.npz');names=[str(v) for v in _z2['names']];AIR={34,35,36,118,120,127,135,217,219}
for key in sys.argv[1].split(','):
    f=RES/f'{key}.pt';t0=time.time();p,l0,w,off,i=torch.load(f);a,k=fr=tuple(map(int,key.split('_')));fk.FLOOR=0. if a in AIR else 1.;fk.WEP=''
    S=[p[None]];rb=[from_robin(names,_z2[q]) for q in (key,f'{a}_{k-1}',f'{a}_{k+1}') if q in _z2.files and np.isfinite(_z2[q][:21]).all()]
    if rb: r=torch.stack(rb);S+=[along(r),fly(r,(1.,))]
    n=[torch.load(q)[0] for q in (RES/f'{a}_{k-1}.pt',RES/f'{a}_{k+1}.pt') if q.exists()]
    if n: S.append(torch.stack(n))
    if a==219: S.append(torch.stack([torch.load(RES/f'{q}.pt')[0] for q in ('45_0','46_0','44_3') if (RES/f'{q}.pt').exists()]))
    pool=sorted(RES.glob('*.pt'));S.append(torch.stack([torch.load(q)[0] for q in pool[::9]]));base=torch.cat(S);few=torch.cat(S[:-1]);T=[base]
    for z in np.arange(0,2*np.pi,np.pi/4):
        for x in (0,np.pi/2,np.pi,-np.pi/2):
            if a in(127,120) or x==0: T.append(turn(turn(few,0,x),2,z))
    c=torch.cat(T);c=torch.cat([c,recentre(c,fr)]);e=quick(c,fr,n=110);ch=[0]
    for j in e.argsort().tolist():
        if all((c[j]-c[q])[:57].norm()>.9 for q in ch): ch.append(j)
        if len(ch)==24: break
    c=torch.cat([c[:1],settle(c[ch[1:]],60)]);c,e=fit(c,fr,45,px=130,dk=4,lr=1.4);c,e=fit(c[e.argsort()[:6]],fr,90,px=200,dk=4,lr=1.);c,e=fit(c[e.argsort()[:2]],fr,130,px=420,lr=.6,tau=(.7,.35),gam=(1.2,.6));j=e.argmin();old=score(p[None],fr).item()
    print(key,len(T),'%.4f -> %.4f'%(old,e[j]),round(time.time()-t0),flush=True)
    if e[j]<old: torch.save((c[j],e[j].item(),w,off,i),RES/f'{key}.tmp');os.replace(RES/f'{key}.tmp',f)
print('done')
