"""cloakfit.py OUT.pt A:F,.. : arms, chest, head and bow of the man in the open cloak. Legs and hips stand as in 3:1; the cloak is a wall of
brown points outside and green ones inside that hides what is behind it."""
import fk;from fk import *
import os,blade
O=W_/sys.argv[1];R=torch.load(O,weights_only=False) if O.exists() else {}
AL={}
for f in sorted(W_.glob('res_[a-b].pt')): AL.update(torch.load(f))
ST=AL[bank(3,1)][0][:NP].clone()
OPEN=json.loads((W_/'open.json').read_text())   # {"a:f": [right angle, left angle]}
LIKE={(272,k):(85,j) for k,j in ((1,3),(2,4),(3,5),(4,5),(5,8),(6,9))};LIKE.update({(t,k):(b,k) for t,b in ((274,87),(277,90),(280,93),(281,94)) for k in range(8)});LIKE.update({(135,k):(135,k) for k in range(5)})
PR=np.array([(0,11.9,9.3),(2.6,11.0,8.5),(10,11.1,8.4),(20,11.3,8.0),(30,10.7,7.5),(38,10.4,6.8),(42.5,10.2,6.0),(45.5,9.0,5.4),(47.3,6.6,5.)])
def wall(op):
    P=[];C=[];r=[]
    for z in np.arange(1.,47.5,1.7):
        w,d=np.interp(z,PR[:,0],PR[:,1]),np.interp(z,PR[:,0],PR[:,2]);f=1-min(1,max(0,(z-37)/7.5));a0,a1=np.pi/2+max(.05,op[1]*f),np.pi/2+2*np.pi-max(.05,op[0]*f)
        for a in np.linspace(a0,a1,34):
            k=(abs(np.cos(a)/w)**2.5+abs(np.sin(a)/d)**2.5)**-.4
            for q,c,rr in ((1.3,(.43,.25,.06),1.35),(3.2,(.16,.31,.20),.95)): P.append((1.+np.cos(a)*(k-q),-.5+np.sin(a)*(k-q),z));C.append(c);r.append(rr)
    return T_(P),T_(C),T_(r)
HO=T_([(x,y,z) for x,y,z in ((0,-4,-3),(0,-2.5,-.5),(-2.2,-2,-1),(2.2,-2,-1),(-2.6,.5,1),(2.6,.5,1),(0,.3,2),(-2.8,2.,-1),(2.8,2.,-1),(-2.2,2.6,2),(2.2,2.6,2),(0,2.8,2.8))]);HR=torch.full((len(HO),),2.9);HC=T_([[.47,.28,.07]]).repeat(len(HO),1)
hid=[j for j,i in enumerate(body) if any(n[:3] in('hat','fe0','fe1') or n[:2]=='qu' for n in B[i][0])];_bl=fk.blobs
R0,C0,RB,CB=fk.rad.clone(),fk.col.clone(),fk.radb.clone(),fk.colb.clone()
def dress(op,bw=None):
    WP,WC,WR=wall(op)
    if bw is not None: WP=torch.cat([WP,bw]);WC=torch.cat([WC,T_([[.60,.41,.22]]).repeat(len(bw),1)]);WR=torch.cat([WR,torch.full((len(bw),),.6)])
    n=len(WP);a=R0.clone();b=RB.clone();a[hid]=b[hid]=-30.;a[len(body):]=-30.;b[len(body):len(body)+NS]=-30.
    fk.rad=torch.cat([a,HR,WR]);fk.col=torch.cat([C0,HC,WC]);fk.radb=torch.cat([b,HR,WR]);fk.colb=torch.cat([CB,HC,WC])
    base=lambda J:_bl(J) if J.shape[1]==len(N) else torch.cat([_bl(J[:,:len(N)])[:,:-NB],J[:,len(N)+1:]],1)
    fk.blobs=lambda J:torch.cat([base(J),J[:,I['head']][:,None]+HO,WP[None].expand(len(J),-1,-1)],1)
def frm(b):
    v=Z[f'{b[0]}_{b[1]}'];nm=list(Z['names']);p=params(v[:len(N)]);p[:21]=torch.cat([ST[:9],p[9:21]]);p[21:39]=ST[21:39];p[57:67]=ST[57:67]
    if v[nm.index('bowF'),0]!=1: return p,False
    G,U,D=(T_(v[nm.index('bow'+c)]) for c in 'GUD');u=un(U-D);w=(U+D)/2-G;return torch.cat([p,u,un(w),torch.tensor([2*float(np.arctan2(float(w.norm()),float((U-D).norm()/2)))]),torch.zeros(3)]),True

def rot(n,ang,g):
    ax=un(torch.randn(n,3,generator=g));t=torch.randn(n,1,generator=g)*ang;return ax,t
def turned(v,ax,t): return v*torch.cos(t)+cr(ax,v.expand_as(ax))*torch.sin(t)+ax*dt(ax,v.expand_as(ax))[:,None]*(1-torch.cos(t))
def findbow(fr,starts,held):
    """Grip, axes and bend of the bow: all of it inside the outline from all 16 sides, and as little as possible hidden before the body."""
    H=blade.thin(fr);g=torch.Generator().manual_seed(1);best=None
    for G0,u0,v0,t0_ in starts:
        G,u,v,th=[x[None] for x in (G0,u0,v0,t0_)]
        for r,(sg,sa,n) in enumerate(((5.,.7,24000),(2.5,.35,12000),(1.2,.17,8000),(.6,.09,6000),(.3,.05,4000))):
            k=len(G);j=torch.randint(k,(n,),generator=g);ax,t=rot(n,sa,g);uu=turned(u[j],ax,t);vv=turned(v[j],ax,t);GG=G[j]+torch.randn(n,3,generator=g)*sg;tt_=(th[j]+torch.randn(n,1,generator=g)*.15*.6**r).clamp(.35,1.1);uu[:k],vv[:k],GG[:k],tt_[:k]=u,v,G,th
            B_=bow(GG,uu,vv,tt_);L_=B_[:,1:1+2*NL];h=blade.look_(H,L_);e=h.mean(1)-.0006*(GG-G0).norm(dim=1)-.03*(1-dt(uu,un(u0).expand_as(uu)))-.02*(tt_[:,0]-t0_[0]).abs()
            if not held: e=e+.25*blade.look_(H,B_[:,1+2*NL:]).mean(1)
            o=e.argsort(descending=True)[:40];G,u,v,th=GG[o],uu[o],vv[o],tt_[o];sco=e[o[0]].item();hh=h[o[0]].mean().item()
        if best is None or sco>best[0]: best=(sco,hh,G[0],u[0],v[0],th[0])
    return best
def armto(p,G,w):
    J=joints(p[None])[0][0];s=J[I['sh'+w]];o=[];a0=39 if w=='L' else 48
    for m in (un(G-s),un(un(G-s)+T_([0,0,.6])),un(un(G-s)-T_([0,0,.6]))):
        x=G-m*L['hd']-s;d=float(x.norm());a,b=L['ua'],L['fa'];x=un(x);d=min(max(d,2.),(a+b)*.999);c=(a*a+d*d-b*b)/(2*a*d);h=max(1-c*c,0)**.5*a;e1=un(cr(x,T_([.3,.4,1.])));e2=cr(x,e1)
        for t in np.arange(8)*np.pi/4: e=s+x*a*c+h*(e1*float(np.cos(t))+e2*float(np.sin(t)));q=p.clone();q[a0:a0+3]=un(e-s);q[a0+3:a0+6]=un(s+x*d-e);q[a0+6:a0+9]=m;o.append(q)
    return torch.stack(o)
ALT={(272,3):((85,5),(85,6)),(272,4):((85,5),(85,6),(85,7)),(272,5):((85,7),(85,8)),(272,6):((85,8),(85,9),(87,0))}
for s in sys.argv[2].split(','):
    a,k=map(int,s.split(':'));i=bank(a,k)
    if i in R and not os.environ.get('AGAIN'): continue
    t0=time.time();src=[frm(b) for b in ALT.get((a,k),(LIKE[a,k],))];hb=any(h for _,h in src) and not (a==272 and k<3);held=(a,k) in((274,5),(274,6),(277,1),(277,2));bw=None;Bo=None
    if hb:
        st=[]
        for p,h in src:
            if h: J=joints(p[None])[0][0];st.append((J[len(N)+1],un(p[67:70]),un(p[70:73]),p[73:74]))
        for v in R.values():
            if len(v)>4 and v[4] is not None: st.append(v[4])
        f=findbow((a,k),st,held);Bo=f[2:];bw=bow(*[x[None] for x in Bo])[0,1:1+2*NL];print(s,'bow inside',round(f[1],3),'grip',Bo[0].numpy().round(1),end=' ',flush=True)
    dress(OPEN[s],bw);S=[]
    if hb: NK=Bo[0]+un(Bo[2]-un(Bo[1])*(Bo[2]@un(Bo[1])))*20.
    for p,_ in src:
        p=p[:NP]
        for t in (0,-.5,.5): q=torch.cat([ST[:9],turn(p[None],t,2)[0][9:21],ST[21:39],p[39:57],ST[57:67]]);S+=(list(torch.cat([armto(x,NK,'R') for x in armto(q,Bo[0],'L')[::3]])) if held else list(armto(q,Bo[0],'L'))) if hb else [q]
    S=torch.stack(S);free=torch.ones(NP,dtype=torch.bool);free[21:39]=False;free[57:58]=False;free[61:67]=False;kw=dict(free=free,grip=([('haL',Bo[0])] if hb else [])+([('haR',NK)] if hb and held else []))
    b=S[quick(S,(a,k),n=60).argsort()[:4]];b,e=fit(b,(a,k),60,px=110,dk=4,lr=1.1,**kw);b=b[e.argsort()[:2]]
    for rnd in range(2):
        c=[b[:1]]
        for l in ((2,) if held else (3,) if hb else (2,3)): q=randlimb(b,l,140,torch.Generator().manual_seed(rnd*7+l));v=quick(q,(a,k),n=60,tau=.7);c.append(q[v.argsort()[:3]])
        b,e=fit(torch.cat(c+[b[1:]]),(a,k),50,px=110,dk=4,lr=.9,**kw);b=b[e.argsort()[:2]]
    b,e=fit(b,(a,k),110,px=300,dk=2,lr=.5,**kw);j=int(e.argmin());p=b[j];J=joints(p[None])[0][0];ar=None
    if (a,k) in((274,2),(274,3),(274,4)) or held:   # the arrow from the right hand: inside the outline all along
        H=blade.thin((a,k));h=J[I['haR']];d=un(torch.randn(20000,3,generator=torch.Generator().manual_seed(2)));tt_=torch.linspace(3,24,22)[None,:,None];off=torch.randn(20000,3,generator=torch.Generator().manual_seed(3))*1.;e2=blade.look_(H,h+off[:,None]+d[:,None]*tt_).mean(1)
        e2=e2-.06*(1-dt(d,un(T_([0,.8,-.4])).expand_as(d)))
        q=int(e2.argmax());ar=(h+off[q],d[q])
        if held or (a,k)==(274,4): ar=(h,un(Bo[0]-h))
        print('arrow',round(e2[q].item(),2),d[q].numpy().round(2),end=' ')
    R[i]=(p,e[j].item(),s,ar,Bo);torch.save(R,O);print('loss',round(e[j].item(),4),'hand off',None if not hb else round((J[I['haL']]-Bo[0]).norm().item(),1),round(time.time()-t0),flush=True)
