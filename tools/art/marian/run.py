"""run.py ANIM[:FRAME],.. [redo=1] [starts=ANIM:FRAME,..] : solves each distinct picture -> res.pt {bank id: (pose, loss)}. Starts: the calibration poses, what is solved already, the picture before."""
from fk import *
from calib_frames import FR
OUT=W_/'res.pt';res=torch.load(OUT) if OUT.exists() else {};opt=dict(s.split('=') for s in sys.argv[2:]);cal=torch.load(W_/'calib.pt');prev=None
for s in sys.argv[1].split(','):
    a=int(s.split(':')[0]);F_=look.byid[a][8]['frames'];ks=[int(s.split(':')[1])] if ':' in s else range(len(F_))
    for k in ks:
        i=bank(a,k)
        if i in res and 'redo' not in opt: prev=res[i][0];continue
        t0=time.time();c=torch.cat([cal]+[v[0][None] for v in res.values()]);c=torch.cat([c,mirror_legs(c)]);e=quick(c,(a,k),n=110);c=c[e.argsort()[:3]]
        if prev is not None: c=torch.cat([c,prev[None]])
        c,e=fit(c,(a,k),90,px=170,dk=4,lr=1.1);p,e2=fit(c[e.argsort()[:1]],(a,k),150,px=420,lr=.6,tau=(.7,.35),gam=(1.2,.6))
        res[i]=(p[0],e2.item());prev=p[0];torch.save(res,OUT);print(a,k,i,[round(v,4) for v in e.tolist()],'->',round(e2.item(),4),round(time.time()-t0),flush=True)
