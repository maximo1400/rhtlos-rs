"""lib.py ids.. : starts taken from ALL solved poses, each also turned forward and back about the hips' axis (env PART, PITCH=list)"""
import sys,os;sys.path.insert(0,"/home/max/.cache/robinhood-rs/remake/soldier_a")
_a=sys.argv[1:];sys.argv=sys.argv[:1]
from improve import *
import improve as im_
D=torch.load(W/'fits_all.pt')[1];FITS.update(D);PIT=[int(x) for x in os.environ.get('PITCH','0,-30,30').split(',')]
def turned(S,ang,tgt):
    P=S['P'];x=un(P[I['hiR']]-P[I['hiL']]);x=un(x*torch.tensor([1.,1.,0]));cen=P.mean(0);a=math.radians(ang);K_=torch.tensor([[0,-x[2],x[1]],[x[2],0,-x[0]],[-x[1],x[0],0]]);R=torch.eye(3)+math.sin(a)*K_+(1-math.cos(a))*K_@K_
    return {**S,**{k:((v-cen)@R.T+tgt if k in('P','sC','gG','bC') else v@R.T) for k,v in S.items() if k in('P','sC','gG','bC','su','sn','gu','bu')}}
for i in map(int,_a):
    t0=time.time();sw=sword(i);tgt=D[i][0]['P'].mean(0);c=[]
    with torch.no_grad():
        for j in D:
            if j in CARRIED or j==i: continue
            for ang in PIT: S=turned(D[j][0],ang,tgt);c.append((float(full(S,t,i,sw,(0,6,11))),j,ang))
    c.sort();t1=time.time()-t0;got=[];seen=set()
    for e,j,a in c:
        if (j//3,a) in seen: continue
        seen.add((j//3,a));got.append((fit(turned(D[j][0],a,tgt),t,i,50,.3,sword=sw,m=70),j,a))
        if len(got)>=9: break
    got.sort(key=lambda v:v[0][1]);print(i,round(t1),[(round(f[1],3),j,a) for f,j,a in got],flush=True);best=D[i]
    for f,j,a in got[:4]:
        f=fit(f[0],t,i,130,.1,tau0=.6,sword=sw)
        if f[1]<best[1]: best=f
    FITS[i]=best;improve(i);print(i,'was',round(D[i][1],4),'now',round(FITS[i][1],4),round(time.time()-t0),flush=True)
