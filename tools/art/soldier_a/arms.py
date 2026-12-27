"""Search for the sword arm: over all directions of upper arm, forearm and blade, by outlines alone."""
from track import *
from scipy.ndimage import distance_transform_edt as edt
def rest(S,i,skip):
    """Distance to the figure per view; pixels the rest of the body leaves unexplained."""
    C,r,_,nb,nr,ins=scene(S,t,False);ok=torch.ones(len(C),dtype=bool);n=len(SEG['arm'])+1;one=n+len(SEG['leg'])+len(SEG['foot'])
    if skip=='R': ok[one:one+len(SEG['arm'])]=False;ok[2*one-1]=False
    C,r=C[ok],r[ok];Q=[];U=[]
    for d in range(16):
        on=_al[IDX[i],d]>200;Q.append(np.minimum(edt(~on),6));y,x=np.nonzero(on);p=T_(np.stack([x+.5-X0,y+.5-Y0],1));X,Y,_=proj(C,d);U.append(p[~(((p[:,:1]-X)**2+(p[:,1:]-Y)**2)<(r+1.3)**2).any(1)])
    return T_(np.stack(Q)),U
from sfit import _al
def search(S,i,n=3000,it=30,top=2,blade=True):
    Q,U=rest(S,i,'R');P=S['P'];sh=P[I['shR']];l1,l2,l3=t['len'][:3];LB=float(t['lg'][0]);w=torch.linspace(0,1,5)[None,:,None];wb=torch.linspace(-.1,1,11)[None,:,None]
    V=[(d,u[torch.randperm(len(u))[:30]]) for d,u in enumerate(U) if len(u)>4]
    def pts(X):
        a,b,c=X;e=sh+a*l1;h=e+b*(l2+l3);o=[sh+(e-sh)[:,None]*w,e[:,None]+(h-e)[:,None]*w]
        if blade: o.append(h[:,None]+c[:,None]*wb*LB)
        return torch.cat(o,1)
    def score(X):
        C=pts(X);o=0
        for d in range(16):
            x,y,_=proj(C.reshape(-1,3),d);o=o+Q[d][(y+Y0).floor().long().clamp(0,149),(x+X0).floor().long().clamp(0,159)].reshape(len(C),-1).mean(1)/16
        for d,u in V: x,y,_=proj(C.reshape(-1,3),d);x,y=x.reshape(len(C),-1),y.reshape(len(C),-1);o=o+.8/len(V)*((x[:,:,None]-u[:,0])**2+(y[:,:,None]-u[:,1])**2).min(1)[0].sqrt().clamp(max=7).mean(1)
        return o
    sc=lambda X:torch.cat([score([x[k:k+500] for x in X]) for k in range(0,len(X[0]),500)])
    X=[un(torch.randn(n,3)) for _ in range(3)];X[0][0],X[1][0],X[2][0]=un(P[I['elR']]-sh),un(P[I['wrR']]-P[I['elR']]),un(S['gu']);s=sc(X);k=s.argsort()[:60];X=[x[k] for x in X];s=s[k];g=.5
    for _ in range(it):
        N_=[un(x.repeat(6,1)+torch.randn(360,3)*g) for x in X];s2=torch.cat([s,sc(N_)]);A=[torch.cat([a,b]) for a,b in zip(X,N_)];j=s2.reshape(7,-1).argmin(0)*60+torch.arange(60);X=[a[j] for a in A];s=s2[j];g*=.94
    o=[];k=s.argsort();got=[]
    for j in k:
        v=torch.cat([x[j] for x in X[:3 if blade else 2]])
        if all((v-q).norm()>.8 for q in got):
            got.append(v);q=P.clone();a,b,c=[x[j] for x in X];q[I['elR']]=sh+a*l1;q[I['wrR']]=q[I['elR']]+b*l2;q[I['haR']]=q[I['wrR']]+b*l3;o.append({**S,'P':q,'gG':q[I['haR']].clone(),'gu':c.clone()})
        if len(o)>=top: break
    print('  search',i,'best',s[k][:3].numpy().round(3),flush=True);return o
