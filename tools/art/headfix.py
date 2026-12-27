"""headfix.py FOLDER KEY...: finds only the head again (place and direction of the face); arms, trunk and gear stay. JOBS=n. Writes FOLDER/poses.npz (the file before: poses_heads.npz)"""
import sys,os;from pathlib import Path
import arms as T;from arms import Q,ix,z,D,Fig,unit,DIRS,get_context
import numpy as np
keys=sys.argv[2:] or T.args
g=lambda v,n:v[ix[n]]
good=[k for k in z if k[0].isdigit()];LEN=float(np.median([np.linalg.norm(z[k][ix['head']]-(z[k][ix['shL']]+z[k][ix['shR']])/2) for k in good]))
def one(key):
    v0=z[key].astype(float);tg=Q.target(key,DIRS);rng=np.random.default_rng(1);s=(g(v0,'shL')+g(v0,'shR'))/2;F=Fig(v0,tg);old=F(v0);u=unit(s-(g(v0,'hiL')+g(v0,'hiR'))/2)
    def at(d):v=v0.copy();v[ix['head']]=s+d;return v
    c=[(old,g(v0,'head')-s)]
    for _ in range(140):
        d=unit(u*.9+rng.standard_normal(3)*.7)*LEN*rng.uniform(.88,1.06);c.append((F(at(d)),d))
    best=(old,v0)
    for _,d in sorted(c,key=lambda t:t[0])[:4]:
        b=None
        for face in [None,unit(d*0+np.cross(u,g(v0,'shR')-g(v0,'shL'))+.42*u)] if 'face' in ix else [None]:
            v=at(d)
            if face is not None:v[ix['face']]=face
            G=Fig(v,tg);e=(G(v),d,G,v)
            if b is None or e[0]<b[0]:b=e
        val,d,G,v=b
        for i in range(60):
            q=d+rng.standard_normal(3)*(.9 if i<30 else .35);n=np.linalg.norm(q);q*=np.clip(n,LEN*.85,LEN*1.08)/n;w=v.copy();w[ix['head']]=s+q;t=G(w)
            if t<val:val,d=t,q
        v[ix['head']]=s+d;val=Fig(v,tg)(v)
        if val<best[0]:best=(val,v)
    return key,old,best[0],best[1]
if __name__=='__main__':
    old={k:z[k].copy() for k in z};n=[]
    with get_context('fork').Pool(int(os.getenv('JOBS','4'))) as P:
        for k,a,b,v in P.imap_unordered(one,keys):
            if b<a-.005:
                n.append((round(a-b,3),k))
                for q in old:
                    if q[0].isdigit() and old[q].shape==old[k].shape and np.array_equal(old[q],old[k],equal_nan=True):z[q]=v.astype(z[q].dtype)
    np.savez(D/'poses_heads.npz',**old);np.savez(D/'poses.npz',**z);print(len(n),'heads moved',sorted(n,reverse=True))
