"""calib.py STEPS [--fresh] : each calibration picture fitted alone, then lengths, widths and cloth solved over all together -> shape.pt, calib.pt."""
from fk import *
FR=[(3,0),(3,3),(6,0),(6,3),(6,7),(6,12),(6,16),(10,3),(10,9)]
n=int(sys.argv[1]);f=W_/'calib.pt';t0=time.time()
if f.exists() and '--fresh' not in sys.argv: P=torch.load(f)
else:
    P=[]
    for fr in FR:
        c=torch.cat([robin(fr[0]),robin(3)[:1]]+[q[None] for q in P]);c=torch.cat([c,mirror_legs(c)]);z=c.clone();z[:,2]-=3;c=torch.cat([c,z]);c=fly(c,(0,.6,1.1)) if fr[0]==10 else c;s=quick(c,fr);c=c[s.argsort()[:5]]
        c,s=fit(c,fr,120,px=140,dk=4,lr=1.3);p,s=fit(c[s.argsort()[:2]],fr,200,px=300,lr=.8);i=s.argmin();P.append(p[i]);print(fr,[round(v,4) for v in s.tolist()],round(time.time()-t0),flush=True);torch.save(torch.stack(P),f)
    P=torch.stack(P);draw(P,FR,W_/'tmp/cal0.png')
if n==0: sys.exit()
lrs=lrs_(.5);Q=(P/lrs).requires_grad_();S={k:({q:x.clone().requires_grad_() for q,x in v.items()} if isinstance(v,dict) else v.clone().requires_grad_()) for k,v in SH.items()}
b=dict(rw=.015,rd=.015,hem=.02,tw=.0,td=.0,ty=.01,top=.012,row=.015,col=.015,thick=.004,hood=.01,face=.006)
opt=torch.optim.Adam([{'params':[Q],'b':1.},{'params':list(S['L'].values()),'b':.02}]+[{'params':[S[k]],'b':v} for k,v in b.items()],lr=1.)
for i in range(n):
    t=i/n
    for g in opt.param_groups: g['lr']=g['b']*(1-.85*t)
    E=0
    for j in np.random.permutation(len(FR))[:2]:
        p=(Q*lrs)[j:j+1];J,F=joints(p,S);k=np.random.randint(2);E=E+(loss(p,J,F,FR[j],list(range(k,16,2)),380,1.-.6*t,1.8-1.2*t,S=S)+reg(p,J,F,S)).sum()
    E=E+.004*sum((S['L'][k]-L[k])**2 for k in L)+sum(w*((S[k]-SH0[k])**2).mean() for k,w in dict(rw=.02,rd=.02,tw=.02,td=.02,ty=.02,top=.03,row=.001,col=.001,hood=.02,face=.05,hem=.02,thick=.1).items())
    E=E+.02*((S['rw'][1:]-S['rw'][:-1])**2).sum()+.02*((S['rd'][1:]-S['rd'][:-1])**2).sum()
    E.backward();opt.step();opt.zero_grad()
    if i%100==0: print(i,round(E.item()/2,4),round(time.time()-t0),flush=True)
det=lambda v:{k:det(x) for k,x in v.items()} if isinstance(v,dict) else v.detach()
S=det(S)
S['top']=(S['top']+S['top'].flip(0)*T_([-1,1,1]))/2;S['L']['hx']*=0
torch.save(S,W_/'shape.pt');SH.update(S);P=(Q*lrs).detach();torch.save(P,f)
print({k:round(float(v),2) for k,v in S['L'].items()});print({k:S[k].numpy().round(1).tolist() for k in ('rw','rd','tw','td','ty','row','col','hem','thick')});print([(fr,round(score(p[None],fr).item(),4)) for fr,p in zip(FR,P)])
draw(P,FR,W_/'tmp/cal.png')
