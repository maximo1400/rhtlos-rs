"""arms.py ANIM,.. : tries other ways of holding each arm on the solved pictures, keeps the better -> res.pt"""
import fk;from fk import *
fk.ARMW=1.5;fk.BENT=float(os.environ.get('BENT','0'));OUT=W_/'res.pt';res=torch.load(OUT);gen=torch.Generator().manual_seed(2);done=set()
for a in map(int,sys.argv[1].split(',')):
    for k in range(len(look.byid[a][8]['frames'])):
        i=bank(a,k);fr=(a,k)
        if i in done: continue
        done.add(i);t0=time.time();b=res[i][0][None];s0=score(b,fr).item();Rc=frame6(b[:,9:15])[0]
        for q,o in ((-1.,39),(1.,48)):
            n=140;r=lambda s:torch.randn(n,3,generator=gen)*s;u=un(r(.7)+T_([[q*.5,-.1,-.6]]));f=un(r(.8)+T_([[0,.7,0.]]));Q=b.repeat(n,1)
            for j,v in enumerate((u,f,f)): Q[:,o+3*j:o+3+3*j]=v@Rc.T
            with torch.no_grad(): e=torch.cat([score(q_,fr,range(0,16,3),260,.6,1.) for q_ in Q.split(40)])
            c=torch.cat([b,Q[e.argsort()[:4]]]);c,e=fit(c,fr,60,px=220,dk=4,lr=.7);b=c[e.argsort()[:1]]
        b,e=fit(b,fr,90,px=450,lr=.5,tau=(.6,.35),gam=(1.,.6))
        if e.item()<s0: res[i]=(b[0],e.item());torch.save(res,OUT)
        print(a,k,round(s0,4),'->',round(e.item(),4),round(time.time()-t0),flush=True)
