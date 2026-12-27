"""finish.py OUT ANIM,.. : res_*.pt -> poses. Scabbard and slow cycles smoothed, standing feet held still; lengths stay."""
from fk import *
from mk import scab
OUT=sys.argv[1];AN=list(map(int,sys.argv[2].split(',')));R={}
for f in sorted(W_.glob('res_[a-r].pt')): R.update(torch.load(f))
def norm(p):
    p=p.clone();p=p[:NP]
    for a in (3,9,15): X=frame6(p[None,a:a+6])[0];p[a:a+3],p[a+3:a+6]=X[:,0],X[:,2]
    for a in list(range(21,57,3))+[64]: p[a:a+3]=un(p[a:a+3])
    return p
P={i:norm(v[0]) for i,v in R.items()}
RT=lambda p:frame6(p[None,3:9])[0]
for k in range(9):   # here Robin's own arms sit as well on the picture, and swing evenly
    q=norm(params(Z[f'10_{k}']));i=bank(10,k);P[i][39:57]=q[39:57]
FX=np.load(W_/'robin_run_fix.npz')
for a,k in ((9,0),(10,9),(10,10),(10,11),(12,0)):   # the trailing right leg as corrected for Robin himself
    v=lambda n:T_(FX[f'{a}_{k}'][I[n]]);i=bank(a,k)
    for j,(b,c) in enumerate((('hiR','knR'),('knR','anR'),('anR','toR'))): P[i][30+3*j:33+3*j]=un(v(c)-v(b))
def between(i,b,c,ss):
    for s in ss: P[i][s]=.5*(P[b][s]+P[c][s])
    P[i]=norm(P[i])
R_ARM,L_ARM=slice(48,57),slice(39,48)
between(bank(6,1),bank(6,0),bank(6,2),(R_ARM,L_ARM));between(bank(3,0),bank(3,1),bank(3,len(look.byid[3][8]['frames'])-1),(R_ARM,))
for a in (6,10):   # the gloved hand carries on the forearm
    for i in {bank(a,k) for k in range(len(look.byid[a][8]['frames']))}:
        for s in (45,54): P[i][s:s+3]=un(.4*P[i][s:s+3]+.6*un(P[i][s-3:s]))
wd=lambda k:RT(P[bank(10,k)])@un(P[bank(10,k)][64:67])   # lost scabbards: hanging as before and after, in space
u,v=wd(13),wd(0)
for j,k in ((1,14),(2,15)):
    i=bank(10,k);d=RT(P[i]).T@un(u*(3-j)/3+v*j/3);P[i][64:67]=d;P[i][61:64]=T_([-6.6,-1.,2.2])+d*(21.5-L['staff']/2)
def drop(p,deg):
    """Elbows swung down about the line from shoulder to wrist, hands where they are."""
    p=p.clone()
    for s,q in ((39,-1),(48,1)):
        u,f=p[s:s+3]*L['ua'],p[s+3:s+6]*L['fa'];x=un(u+f);best=None
        for t in np.radians(np.linspace(-deg,deg,41)):
            c,sn=float(np.cos(t)),float(np.sin(t));v=u*c+cr(x,u)*sn+x*(x@u)*(1-c)
            if best is None or v[2]<best[2]: best=v
        w=u+f;p[s:s+3]=un(best);p[s+3:s+6]=un(w-best)
    return p
for i in {bank(a,k) for a,k in ((0,0),(0,1),(0,2),(0,3),(1,1),(1,2),(1,5),(1,6),(2,1))}: P[i]=drop(P[i],14)
P0={i:p.clone() for i,p in P.items()}
LOOPS=json.loads((W_/'loops.json').read_text())   # {anim: weight of each neighbour}, whole cycles
for a,w in LOOPS.items():
    fr=[bank(int(a),k) for k in range(len(look.byid[int(a)][8]['frames']))]
    if any(i not in P for i in fr): continue
    n=len(fr);S={i:P[i] for i in fr}
    for k,i in enumerate(fr):
        v,b,c=S[i],S[fr[k-1]],S[fr[(k+1)%n]];m=(1-2*w)*v+w*(b+c);m[:3]=(1-w)*v[:3]+w/2*(b[:3]+c[:3]);m[61:67]=.4*v[61:67]+.3*(b[61:67]+c[61:67]);P[i]=norm(m)
def pin(p,feet):
    q0=norm(p);d=torch.zeros(NP,requires_grad=True);idx=[0,1,2]+[21+3*k+j for s in feet for k in ((0,1,2) if s=='L' else (3,4,5)) for j in range(3)];M=torch.zeros(NP);M[idx]=1;opt=torch.optim.Adam([d],lr=.02);J0=joints(q0[None])[0][0];sc_=torch.cat([torch.ones(3)*5,torch.ones(NP-3)])
    for _ in range(300):
        J=joints((q0+d*M*sc_)[None])[0][0];e=sum(((J[I['an'+s]]-v[0])**2).sum()+((J[I['to'+s]]-v[1])**2).sum() for s,v in feet.items())+.08*((J-J0)**2).sum(1).mean();e.backward();opt.step();opt.zero_grad()
    return norm((q0+d*M*sc_).detach())
goal={}
for side,group in json.loads((W_/'feet.json').read_text()):
    ids=list(dict.fromkeys(bank(*g) for g in group))
    if any(i not in P for i in ids): continue
    J=[joints(P[i][None])[0][0] for i in ids];an=torch.stack([j[I['an'+side]] for j in J]);to=torch.stack([j[I['to'+side]] for j in J]);print('foot',side,group[0],len(ids),'slid',np.ptp(an.numpy(),0).round(1),np.ptp(to.numpy(),0).round(1))
    for i in ids: goal.setdefault(i,{})[side]=(an.median(0)[0],to.median(0)[0])
for i,g in goal.items(): P[i]=pin(P[i],g)
print('changed most',sorted([(round((joints(P[i][None])[0][0,:22]-joints(P0[i][None])[0][0,:22]).norm(dim=-1).max().item(),1),ID[i]) for i in P])[::-1][:10])
ON=[str(n) for n in Z['names']]+['sc0','sc1','clF','clG'];out={}
for a in AN:
    for k in range(len(look.byid[a][8]['frames'])):
        i=bank(a,k)
        if i==bank(134,0): continue
        if i not in P: print('missing',a,k);continue
        J,F=joints(P[i][None]);h=J[0,I['head']];H=F[2][0];o=np.full((len(ON),3),np.nan);o[:len(N)]=J[0].numpy();o[ON.index('hdf')]=(h+10*H[:,1]).numpy();o[ON.index('hdu')]=(h+10*H[:,2]).numpy()
        o[ON.index('sc0')],o[ON.index('sc1')]=scab(P[i]);o[[ON.index(n) for n in('bow0','bow1','bow2')]]=np.nan;out[f'{a}_{k}']=o
CL=[(a,k) for a,k in ((134,0),(135,0),(272,0),(275,0),(276,0),(277,0)) if bank(a,k)==bank(134,0)]
if '3_1' in out:   # wrapped in the cloak he stands as in 3:1; only face and boots show
    for a,k in CL:
        if a!=134 and a not in AN: continue
        o=out['3_1'].copy();o[ON.index('sc0')]=o[ON.index('sc1')]=np.nan;o[ON.index('clF')]=(1,0,0);o[ON.index('clG')]=(1.,-.5,0);out[f'{a}_{k}']=o
np.savez(W_/OUT,names=np.array(ON),cam=np.array(cam),**out);print(len(out),'frames',len({bank(*map(int,k.split('_'))) for k in out}),'distinct')
