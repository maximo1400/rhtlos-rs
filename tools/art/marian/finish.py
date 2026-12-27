"""finish.py : res.pt and res/ -> poses.npz. Walk and run smoothed round their loops, idling lightly, standing feet held still; all by turning bones, so lengths never change. The cloak's points c0.. go along."""
from fk import *
res=torch.load(W_/('res2.pt' if (W_/'res2.pt').exists() else 'res.pt'));P={i:pad(v[0].clone()) for i,v in res.items()}
def closed(J):
    """134: she stands with the cloak drawn shut all round; its two edges meet in front, the shoe tips show."""
    C,P_=J[I['chest']],J[I['pelvis']];g=torch.zeros(NR,NC,3);b=torch.linspace(-1,1,NC)*np.radians(176)
    for i in range(NR):
        t=i/(NR-1);c=C*(1-min(t*2.2,1))+P_*min(t*2.2,1);w=min(1.,.8+t*1.2)
        g[i,:,0]=c[0]+6.9*w*torch.sin(b);g[i,:,1]=c[1]-5.2*w*torch.cos(b)+.3;g[i,:,2]=(C[2]-.6)*(1-t)+1.*t+2.6*t**12*(b.abs()/3.07)**8+2.2*(1-t)**6*(b.abs()/3.07)**6
    return g.reshape(-1,3)
WP={}   # weapon of a picture, as fitted
for q in sorted((W_/'res').glob('*.pt')):
    v=torch.load(q)
    if v[4] not in P: P[v[4]]=v[0].clone();WP[v[4]]=(v[2],v[3])
ANIMS=[a for a in sorted(look.byid) if a not in(134,136)];seq={a:[bank(a,k) for k in range(len(look.byid[a][8]['frames']))] for a in ANIMS+[134]}
def norm(p):
    p=p.clone()
    for a in (3,9,15): R=frame6(p[None,a:a+6])[0];p[a:a+3],p[a+3:a+6]=R[:,0],R[:,2]
    for a in range(21,57,3): p[a:a+3]=un(p[a:a+3])
    return p
P={i:norm(p) for i,p in P.items()};J_=lambda p:joints(p[None])[0][0]
def say(n,old): e=torch.stack([(J_(P[i])-J_(q)).norm(dim=1) for i,q in old.items()]);c=torch.stack([(P[i]-q)[SL['clo']].reshape(-1,3).norm(dim=1) for i,q in old.items()]);w=e.max(0)[0];print(n,'moved mean %.2f max %.2f'%(e.mean(),e.max()),N[int(w.argmax())],'cloak %.2f %.2f'%(c.mean(),c.max()))
ok=lambda a:all(i in P for i in seq[a])
def cyc(a,keep,legs):
    s=seq[a];old={i:P[i] for i in s};v=np.array([P[i].numpy() for i in s],float);F=np.fft.rfft(v,axis=0);n=np.arange(len(F))[:,None]
    soft=lambda k:np.fft.irfft(F*np.clip(k+1-n,0,1),len(v),axis=0)
    w=soft(keep);w2=soft(legs);w[:,21:39]=w2[:,21:39];w[:,:3]=w2[:,:3]
    for i in set(s): P[i]=norm(T_(np.mean([w[k] for k in range(len(s)) if s[k]==i],0)))
    say(f'loop {a}',old)
if ok(6): cyc(6,4,6)
if ok(10): cyc(10,4,6)
def soft(ids,c=.5):
    old={i:P[i] for i in ids}
    for k,i in enumerate(ids): nb=[ids[j] for j in (k-1,k+1) if 0<=j<len(ids)];P[i]=norm((1-c)*old[i]+c*sum(old[j] for j in nb)/len(nb))
    say('soft',old)
for a in (0,3):
    if ok(a): soft(list(dict.fromkeys(seq[a]))); 
# Standing: the feet in one place through 0-4
ST={i for a in (0,1,2,3,4) for i in seq[a] if i in P}|{seq[5][0],seq[8][1]}&set(P)
def pin(p,goal):
    q0=norm(p);d=torch.zeros(NP,requires_grad=True);M=torch.zeros(NP);M[:3]=5;M[21:39]=1;opt=torch.optim.Adam([d],lr=.02);J0=J_(q0)
    for it in range(220):
        J=J_(q0+d*M);e=sum(((J[I[n]]-v)**2).sum() for n,v in goal.items())+.08*((J-J0)**2).sum(1).mean();e.backward();opt.step();opt.zero_grad()
    q=norm((q0+d*M).detach());return q
if len(ST)>1:
    old={i:P[i] for i in ST};goal={n:torch.stack([J_(P[i])[I[n]] for i in ST]).median(0)[0] for n in ('anL','toL','anR','toR')}
    for i in ST: P[i]=pin(P[i],goal)
    say('standing feet',old)
def joined(p,fwd=7.0):
    """Her forearms crossed, hands together low in front, as she stands in the manual."""
    J=joints(p[None])[0][0];R=frame6(p[None,9:15])[0];h=un(J[I['chest']]-J[I['pelvis']]);L=SH['L'];a,b=float(L['ua']),float(L['fa']+L['hd']);out=p.clone();m=J[I['pelvis']]+h*2.2+un(R[:,1]-h*dt(R[:,1],h))*fwd
    for s,q in ((0,-1),(1,1)):
        t=m-R[:,0]*q*.9+h*(.7 if s else -.3);d=t-J[I['shR' if s else 'shL']];r=float(d.norm().clamp(max=a+b-.05,min=2.));e=un(d);x=(a*a-b*b+r*r)/(2*r);y=max(a*a-x*x,0)**.5;n=q*R[:,0]*1.-R[:,1]*.55;n=un(n-e*dt(n,e));el=e*x+n*y;o=39+9*s;out[o:o+3]=un(el);out[o+3:o+6]=out[o+6:o+9]=un(e*r-el)
    return out
for i in {i for a in (0,1,2,3,4,5) for i in seq[a] if i in P}|{seq[8][k] for k in range(len(seq[8]))}: P[i]=norm(joined(P[i]))   # standing, her hands are joined low in front (the manual)
def phial(a,k):
    """Where the sprite shows the little cyan bottle, from all views in which it is seen."""
    V=views(a,k);M=[];b=[];n=0
    for d in range(16):
        c=V[d].astype(int);m=(c[...,3]==255)&(c[...,2]>110)&(c[...,1]>90)&(c[...,0]<.62*c[...,2])&(c[...,1]>c[...,0]+45)
        if m.sum()>1: y,x=np.nonzero(m);n+=1;M+=[[CO[d],SI[d],0],[SI[d]*sc,-CO[d]*sc,-cc]];b+=[x.mean()+.5-OX-cam[1],y.mean()+.5-OY-cam[2]]
    if n<4: return None
    r=torch.linalg.lstsq(torch.tensor(M),torch.tensor(b).float()[:,None]);q=r.solution[:,0];e=(torch.tensor(M)@q-torch.tensor(b).float()).abs().mean().item();seen.append((a,k,n,round(e,1)));return q if e<2.5 else None
seen=[]
_r=np.load('tools/art/robin/poses.npz');rn=[str(v) for v in _r['names']]
SWORD=set(range(52,80))|{96}|set(range(101,110));BOWS=set(range(85,95))|set(range(110,118))
EX=['bowU','bowD','bowK','arrN','arrT','swT','phial','purse'];names=np.array(N+[f'c{i}' for i in range(NR*NC)]+['shut']+EX);out={};mis=[];nof=[]
def ahead(p,J,a,k):
    """The way of the weapon: as fitted, or, where it could not be found, as in the nearest picture of the same movement, turned with the forearm."""
    s=seq[a];w='sword' if a in SWORD else 'bow';h='R' if w=='sword' else 'L'
    if w=='bow' and a in(85,86) and f'{a}_{k}' in _r.files and _r[f'{a}_{k}'][rn.index('bowF')][0]<.5: return None   # still on her back
    if a==52 and WP.get(s[k],('',9))[1]>.65: return None   # still sheathed
    if WP.get(s[k],('',9))[0][:3]==w[:3]: return p[SL['wep']]
    o=[q for q in range(len(s)) if WP.get(s[q],('',9))[0][:3]==w[:3] and s[q] in P]
    if not o: return None
    q=min(o,key=lambda q:abs(q-k))
    if w=='bow' and abs(q-k)>1 or a in(85,86): return None   # the bow may be on her back or already dropped
    J2=J_(P[s[q]]);fr=lambda J,p:frame6(torch.cat([J[I['ha'+h]]-J[I['el'+h]],frame6(p[None,9:15])[0][:,2]])[None])[0];R=fr(J,p)@fr(J2,P[s[q]]).T;v=P[s[q]][SL['wep']].clone();v[:3]=R@v[:3];v[3:6]=R@v[3:6];nof.append((a,k));return v
def extras(p,J,a,k):
    e=torch.full((len(EX),3),float('nan'));key=f'{a}_{k}';g=lambda n:T_(_r[key][rn.index(n)])
    if a in SWORD:
        v=ahead(p,J,a,k)
        if v is not None: e[5]=J[I['haR']]+un(v[:3])*BLADE
    if a in BOWS:
        v=ahead(p,J,a,k)
        if v is not None:
            u=un(v[:3]);w=un(v[3:6]-u*dt(v[3:6],u));r_=WP.get(seq[a][k],('',9))[0]=='bowr';G=J[I['haR' if r_ else 'haL']];e[0]=G+u*BOW+w*BEND;e[1]=G-u*BOW+w*BEND;e[2]=G+w*BEND
            fl=g('bowF') if key in _r.files else torch.zeros(3)
            if fl[2]>.5 and not r_: e[2]=J[I['haR']]
            if fl[1]>.5 and not r_: e[3]=J[I['haR']];e[4]=e[3]+(un(G-e[3]) if fl[2]>.5 else un(g('arrT')-g('arrN')))*20
    if a in (189,238):
        q=phial(a,k)
        if q is not None: e[6]=q
    if a==125 and key in _r.files and g('purF')[0]>.5: e[7]=J[I['haR']]+T_([0,0,-.6])
    return e
for a in (189,238):   # her right hand holds the bottle
    for k,i in enumerate(seq[a]):
        q=phial(a,k)
        if q is None: continue
        p=P[i];J=J_(p);R=frame6(p[None,9:15])[0];L=SH['L'];u_,b=float(L['ua']),float(L['fa']+L['hd']);d=q-J[I['shR']]
        if d.norm()>u_+b+3: print('bottle out of reach',a,k,round(d.norm().item(),1));continue
        r=float(d.norm().clamp(max=u_+b-.05,min=2.));e=un(d);x=(u_*u_-b*b+r*r)/(2*r);y=max(u_*u_-x*x,0)**.5;n=R[:,0]*.7-T_([0,0,.8]);n=un(n-e*dt(n,e));el=e*x+n*y;p=p.clone();p[48:51]=un(el);p[51:54]=p[54:57]=un(e*r-el);P[i]=norm(p)
for a in ANIMS+[134]:
    for k,i in enumerate(seq[a]):
        if i in P: J=joints(P[i][None])[0];out[f'{a}_{k}']=torch.cat([J[0],closed(J[0]) if a==134 else cloak(P[i][None],J)[0].reshape(-1,3),torch.full((1,3),1. if a==134 else np.nan),extras(P[i],J[0],a,k)]).numpy().astype(float)
        else: mis.append((a,k))
np.savez(W_/'tmp/_p.npz',names=names,cam=cam.numpy(),**out);os.replace(W_/'tmp/_p.npz',W_/'poses.npz');torch.save(P,W_/'final.pt');np.savez(W_/'shape.npz',**{k:SH[k].numpy() for k in ('rw','rd','hem','tw','td','ty')})
print(len(out),'poses; missing',len(mis),mis[:20]);print('phial seen',seen);print('weapon taken from a neighbour',nof)
for a in (6,10):
    if ok(a):
        for s in 'LR': y=np.array([out[f'{a}_{k}'][I['an'+s]] for k in range(len(seq[a]))]);print(a,s,'ankle y',y[:,1].round(1).tolist(),'z',y[:,2].round(1).tolist())
