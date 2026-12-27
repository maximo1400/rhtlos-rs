"""bend.py PART ANIM:FRAME SRC DIRS [ang,..] : SRC's pose with the trunk bent forward by these angles, set on the picture, then fitted (carried 120:2)"""
from fk import *
part=sys.argv[1];fr,src=(tuple(map(int,s.split(':'))) for s in sys.argv[2:4]);D=list(map(int,sys.argv[4].split(',')));allr={};gen=torch.Generator().manual_seed(1)
for f in W_.glob('res_*.pt'):
    for i,v in torch.load(f).items():
        if i not in allr or v[1]<allr[i][1]: allr[i]=v
old=allr[bank(*fr)];M=joints(old[0][None])[0][0][I['bow1']];U=un(old[0][SL['su']]);b=allr[bank(*src)][0];c=centre(fr);S=[]
def rot(R,v,ax,t): return v*np.cos(t)+cr(ax.expand_as(v),v)*np.sin(t)+ax*(v@ax)[...,None]*(1-np.cos(t))
x=un(b[3:6])
for t in (0,.3,.6,.9,1.2):          # chest, head, arms about the hips' axis
    for lt in (-.6,-.3,0,.3):       # legs
        q=b.clone()
        for a in (9,12,15,18): q[a:a+3]=rot(None,q[a:a+3][None],x,-t)[0]
        for a in range(39,57,3): q[a:a+3]=rot(None,q[a:a+3][None],x,-t*.5)[0]
        for a in range(21,39,3): q[a:a+3]=rot(None,q[a:a+3][None],x,lt)[0]
        for dy in (-6,0,6):
            for dz in (-5,0,5): w=q.clone();w[1]+=dy;w[2]+=dz;S.append(w)
S=put_stick(torch.stack(S),M,U);e=quick(S,fr,D,tau=.8);ix=e.argsort()[:14]
P,s=fit(S[ix],fr,150,px=150,dk=3,dirs=D,lr=1.,staff=(M,U),ks=.1);k=s.argsort()[:3];b=P[k[:2]];print(fr,s[k].tolist(),'before',score(old[0][None],fr,D).item())
for r in range(3):
    C=[b[:1]]
    for a in range(4): Q=randlimb(b,a,300,gen);v=quick(Q,fr,D,tau=.7);C.append(Q[v.argsort()[:2]])
    P,s=fit(torch.cat([b[1:2]]+C),fr,100,px=150,dk=3,dirs=D,lr=.8,staff=(M,U),ks=.05);k=s.argsort();b=P[k[:2]]
P,s=fit(b,fr,220,px=400,lr=.5,dirs=D,staff=(M,U),ks=.03,tau=(.6,.4),gam=(1.,.7));k=int(s.argmin());print('->',s.tolist())
f=W_/f'res_{part}.pt';d=torch.load(f) if f.exists() else {};d[bank(*fr)]=(P[k],s[k].item(),'');torch.save(d,f)
