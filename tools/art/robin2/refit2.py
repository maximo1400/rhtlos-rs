"""refit2.py KEY[=SEED,SEED] ... : finds a pose again by colour with the whole figure rebuilt at every try (bone lengths kept, staff left where it is).
Starts: the pose itself, its neighbours and SEEDs, each also turned about the vertical. Writes refit2/KEY.npz. `refit2.py merge KEY..` puts them into poses.npz. JOBS=n"""
import sys,os,time;from pathlib import Path
D=Path(__file__).resolve().parent;args=sys.argv[1:];sys.argv=[sys.argv[0],str(D)];sys.path.insert(0,str(D.parent/'people'))
if args[0]=='merge':
    import numpy as np
    z=dict(np.load(D/'poses.npz'));nm=[str(n) for n in z['names']];x=[n for n in('hqc','hqf','hqu') if n not in nm]
    if x:
        nm+=x;z['names']=np.array(nm)
        for k in z:
            if k[0].isdigit():z[k]=np.concatenate([z[k],np.full((len(x),3),np.nan,z[k].dtype)])
    for k in args[1:]:
        q=np.load(D/'refit2'/f'{k}.npz');z[k]=np.array([q[n] if n in q.files else [np.nan]*3 for n in nm],z[k].dtype)
    np.savez(D/'poses.npz',**z);print('merged',len(args)-1);sys.exit()
import refit as Q,numpy as np
from multiprocessing import get_context
p=Q.p;z=Q.z;unit=Q.unit;cam=Q.cam
import model as M_
_cr=np.cross
def _cross(a,b,*k,**w):
    if k or w or np.ndim(a)!=1 or np.ndim(b)!=1:return _cr(a,b,*k,**w)
    a0,a1,a2=a;b0,b1,b2=b;return np.array((a1*b2-a2*b1,a2*b0-a0*b2,a0*b1-a1*b0))
np.cross=_cross
_T=np.arange(8)*np.pi/4;_C,_S=np.cos(_T)[:,None]*1.02,np.sin(_T)[:,None]*1.02
def _loft(s,mat,rings,sides=20,closed=True,shape=None,dark=None,length=None):
    "coarse and quick: eight sides, no folds"
    K=8;n0=len(s.v);s.k+=1;n=len(rings)
    if n>9:rings=[rings[i] for i in sorted({round(i*(n-1)/8) for i in range(9)})];n=len(rings)
    for q,x,y in rings:s.v.extend(q+x*_C+y*_S)
    for i in range(1,n):
        b=n0+i*K
        for j in range(K):l,r=b+j,b+(j+1)%K;s.f.append((l-K,r-K,r,l))
    s.m.extend([mat]*(K*(n-1)))
    if closed:s.f.append(tuple(range(n0,n0+K)));s.f.append(tuple(range(n0+K*(n-1),n0+K*n)));s.m.extend([mat]*2)
    e=len(s.v)-len(s.t);s.t.extend([(0.,0.,0.)]*e);s.d.extend([0.]*e);s.w.extend([s.line]*e)
M_.Mesh.loft=_loft
DIRS=[0,2,4,6,8,10,12,14];LUT=dict(np.load(D/'tones.npz'));MEAN={}
def color(t):
    if t not in MEAN:MEAN[t]=(LUT[t+'_c'][10:26].mean(0) if t+'_c' in LUT else p.ramp(t)[16])
    return MEAN[t]
def J_(k):return {n:v.astype(float) for n,v in zip(Q.names,z[k]) if np.isfinite(v).all()}
STAFF=('bow0','bow1','bow2');ARM=[('el','sh'),('wr','el'),('ha','wr')];LEG=[('kn','hi'),('an','kn'),('to','an')]
def R3(w):
    a=np.linalg.norm(w)
    if a<1e-9:return np.eye(3)
    x,y,s=w/a;K=np.array([[0,-s,y],[s,0,-x],[-y,x,0]]);return np.eye(3)+np.sin(a)*K+(1-np.cos(a))*K@K
UP=['chest','neck','shL','shR','elL','elR','wrL','wrR','haL','haR','qu0','qu1','qu2','head','hatf','hatt','hatb','fe0','fe1','hqc','hqf','hqu']
HD=['head','hatf','hatt','hatb','fe0','fe1','hqc','hqf','hqu']
def spin(j,names,c,R):
    for n in names:
        if n in j:j[n]=c+R@(j[n]-c)
# parameters: 0-2 shift, 3-5 whole turn, 6-8 upper body, 9-11 head turn, 12-14 head shift, then 3 each for 6 arm and 6 leg bones
SD=np.array([.6]*3+[.12]*3+[.12]*3+[.2]*3+[.25]*3+[.25]*18+[.2]*18);NP=len(SD)
def put(j0,q):
    j={n:v.copy() for n,v in j0.items()};B=[n for n in j if n not in STAFF];piv=(j['hiL']+j['hiR'])/2
    spin(j,B,piv,R3(q[3:6]))
    for n in B:j[n]=j[n]+q[:3]
    piv=piv+q[:3];spin(j,UP,piv,R3(q[6:9]));spin(j,HD,j['neck'].copy(),R3(q[9:12]))
    for n in HD:j[n]=j[n]+q[12:15]
    i=15
    for ch in (ARM,LEG):
        for s in 'LR':
            for k,(n,o) in enumerate(ch):spin(j,[m+s for m,_ in ch[k:]],j[o+s].copy(),R3(q[i:i+3]));i+=3
    return j
def img(j,tg):
    m=p.build(j);V=np.array(m.v,float);F=[];C=[]
    for f,t in zip(m.f,m.m):
        c=color(t)
        for i in range(1,len(f)-1):F.append((f[0],f[i],f[i+1]));C.append(c)
    F=np.array(F,'i');C=np.array(C,'f');X=np.empty((1,len(DIRS),len(V),3),'f')
    for i,d in enumerate(DIRS):
        c,k=np.cos(d*np.pi/8),np.sin(d*np.pi/8);x=V[:,0]*c+V[:,1]*k;y=-V[:,0]*k+V[:,1]*c;h=V[:,2]
        X[0,i,:,0]=(x+55+cam[1])*2;X[0,i,:,1]=(-y*.573576-h*.819152+85+cam[2])*2;X[0,i,:,2]=-y*.819152+h*.573576
    o=np.empty((1,len(DIRS)),'f');Q.cost(1,len(DIRS),len(V),len(F),*[a.ctypes.data for a in (X,F,C,tg[0],tg[1],o)]);return float(o.mean())
UPM,DM=(-.1,1.) if os.getenv('HEAD') else (.45,4.)
def pen(j,grip):
    x=unit(j['shR']-j['shL']);hx=unit(j['hiR']-j['hiL']);pel=(j['hiL']+j['hiR'])/2;ch=(j['shL']+j['shR'])/2;up=unit(ch-pel);bf=unit(np.cross(up,x));hf=unit(np.cross(up,hx));c=0;r=lambda v:max(0.,v)
    c+=.15*r(.5-x@hx)+.1*r(.0-up[2])
    f=unit(j['hqf']-j['hqc']);u=unit(j['hqu']-j['hqc']);c+=.15*r(.25-f@bf)+.15*r(UPM-u@up);d=j['hqc']-j['neck'];c+=.03*r(np.linalg.norm(d)-7.5)+.02*r(DM-d@up)
    a,b=j['bow0'],j['bow2'];w=unit(b-a);L=np.linalg.norm(b-a)
    for s in 'LR':
        th=unit(j['kn'+s]-j['hi'+s]);sn=unit(j['an'+s]-j['kn'+s]);ft=unit(j['to'+s]-j['an'+s]);c+=.1*r(np.cross(th,sn)@hx-.02)+.08*r(-.5-th@sn)+.08*r(.0-ft@unit(-np.cross(hx,sn)*1.))*0
        fw=unit(np.cross(hx,-sn)*-1.);fw=fw if fw@hf>0 or sn@up>-.2 else -fw;c+=.08*r(.3-ft@hf)*(sn@up<-.3)+.08*r(ft@sn-.8)
        c+=.02*r(.8-j['an'+s][2])+.02*r(.2-j['to'+s][2])
        ua=unit(j['el'+s]-j['sh'+s]);fa=unit(j['wr'+s]-j['el'+s]);ha=unit(j['ha'+s]-j['wr'+s]);c+=.08*r(-.8-ua@fa)+.1*r(.8-ha@fa)+.05*r(-.75-ua@bf)+.05*r(-.2-np.cross(ua,fa)@x)
        for n in('wr','ha','el'):
            v=j[n+s]-pel;t=np.clip(v@up/np.linalg.norm(ch-pel),0,1);q=v-t*(ch-pel);c+=.012*r((4.5 if n!='el' else 3.5)-np.linalg.norm(q))
        if s in grip:
            v=j['ha'+s]-a;t=np.clip(v@w,0,L);c+=.006*r(np.linalg.norm(v-t*w)-1.3)
    return c
def reach(j,s,T,pole):
    "arm s bent so that the wrist comes to T, elbow towards pole"
    A=j['sh'+s];a=np.linalg.norm(j['el'+s]-A);b=np.linalg.norm(j['wr'+s]-j['el'+s]);h=np.linalg.norm(j['ha'+s]-j['wr'+s]);d=T-A;D_=min(max(np.linalg.norm(d),abs(a-b)+.8),a+b-.2);d=unit(d);x=(a*a-b*b+D_*D_)/(2*D_);y=np.sqrt(max(a*a-x*x,0));e=unit(pole-d*(pole@d))
    j['el'+s]=A+d*x+e*y;j['wr'+s]=A+d*D_;j['ha'+s]=j['wr'+s]+unit(j['wr'+s]-j['el'+s])*h
def aligned(own):
    "the same hips and legs with breast and head turned back in line with them, hands where they were on the staff or changed over"
    out=[];pel=(own['hiL']+own['hiR'])/2
    for hy in (0,.5,-.5):
        base={n:v.copy() for n,v in own.items()}
        ch=(own['shL']+own['shR'])/2;up=unit(ch-pel);R=R3(up*hy);hx=R@unit(own['hiR']-own['hiL']);spin(base,['hiL','hiR','pelvis'],pel,R)
        for s in 'LR':
            v=base['hi'+s]-own['hi'+s]
            for n in('kn','an','to'):base[n+s]=base[n+s]+v
        for tw in (-.7,-.35,0,.35,.7):
            for lean in (-.35,0,.35):
                j={n:v.copy() for n,v in base.items()};x=unit(hx-up*(hx@up));x=R3(up*tw)@x;x0=unit(j['shR']-j['shL']);x0=unit(x0-up*(x0@up));an=np.arctan2(np.cross(x0,x)@up,x0@x);spin(j,UP,pel,R3(up*an));spin(j,UP,pel,R3(-x*lean))
                u=R3(-x*lean)@up;fw=unit(np.cross(u,x));wf=unit(fw*np.array([1,1,.35]));hu=unit(np.array([0,0,1.])+u*.8);hx_=unit(np.cross(wf,hu));hu=np.cross(hx_,wf)
                if os.getenv('HEAD'):        # the head as another picture holds it, seen from its breast
                    e=head(J_(os.environ['HEAD']));x_=unit(e['shR']-e['shL']);u_=unit((e['shL']+e['shR']-e['hiL']-e['hiR'])/2);E0=np.stack([x_,unit(np.cross(u_,x_)),np.cross(x_,unit(np.cross(u_,x_)))]);E1=np.stack([x,fw,np.cross(x,fw)]);wf=E0@unit(e['hqf']-e['hqc'])@E1;hu=E0@unit(e['hqu']-e['hqc'])@E1
                A=np.stack([unit(j['hqf']-j['hqc']),unit(j['hqu']-j['hqc'])]);M0=np.stack([np.cross(*A),*A],1);M1=np.stack([np.cross(wf,hu),wf,hu],1);RR=M1@np.linalg.inv(M0);spin(j,HD,j['hqc'].copy(),RR);d=j['neck']+u*4.2+wf*1.8-j['hqc']
                for n in HD:j[n]=j[n]+d
                for sw in (0,1):
                    k={n:v.copy() for n,v in j.items()}
                    for s in 'LR':
                        T=own['wr'+('LR'['RL'.index(s)] if sw else s)];w=unit(own['bow2']-own['bow0']);v=T-own['bow0'];t=np.clip(v@w,0,50)
                        if 'R' in os.getenv('GRIP','') and np.linalg.norm(v-t*w)>4:T=own['bow0']+w*np.clip((k['sh'+s]-own['bow0'])@w,3,48)
                        reach(k,s,T,-u*.8+x*(.7 if s=='R' else -.7)-fw*.1)
                    out.append(k)
    return out
def hands(j):
    a,b=j['bow0'],j['bow2'];w=unit(b-a);L=np.linalg.norm(b-a);o=''
    for s in 'LR':
        v=(j['ha'+s]+j['wr'+s])/2-a;t=np.clip(v@w,0,L);o+=s*int(np.linalg.norm(v-t*w)<3.5)
    return o
def head(j):
    m=p.build(j);c,f,u=m.hq;j['hqc']=np.array(c);j['hqf']=c+10*f;j['hqu']=c+10*u;return j
def one(arg):
    key,_,sd=arg.partition('=');t0=time.time();rng=np.random.default_rng(3);tg=Q.target(key,DIRS);own=head(J_(key));old=img(own,tg);a,k=map(int,key.split('_'));S=[key]+[f'{a}_{k+i}' for i in(-1,1) if f'{a}_{k+i}' in z]+[s for s in sd.split(',') if s]
    if os.getenv('LIB'):
        seen=set();BAD=os.environ['LIB'].split(',')+[key]
        for a_ in range(49,112):
            for i_,fr in enumerate(Q.J.byid[a_][0]['frames']) if a_ in Q.J.byid else ():
                if f'{a_}_{i_}' in z and fr[0] not in seen and f'{a_}_{i_}' not in BAD:seen.add(fr[0]);S.append(f'{a_}_{i_}')
    f0=lambda j:img(j,tg)+pen(j,grip);c=[];grip='';oc=(own['pelvis']+own['chest'])/2
    for s in dict.fromkeys(S):
        b=head(J_(s));b.update({n:own[n] for n in STAFF});sh=oc-(b['pelvis']+b['chest'])/2
        for i in range(0,16,2 if os.getenv('LIB') else 1):
            q=np.zeros(NP);q[5]=i*np.pi/8;q[:3]=sh if s!=key else 0
            if s!=key:q[2]=0
            j=put(b,q);c.append((f0(j),s,i,j))
    if os.getenv('ALIGN'):c=[(f0(j),'al',i,j) for i,j in enumerate(aligned(own))]+c
    c.sort(key=lambda t:t[0]);pick=[];n=lambda s:sum(t[1]==s for t in pick)
    for t in c:
        if all(max(np.linalg.norm(t[3][m]-u[3][m]) for m in ('elL','elR','shR','knL','hqf'))>5 for u in pick):pick.append(t)
        if len(pick)==(6 if os.getenv('LIB') else 4):break
    if not any(t[1]==key and t[2]==0 for t in pick):pick.append((f0(own),key,0,own))
    print(key,f'old {old:.3f}','starts',[(t[1],t[2],round(t[0],3)) for t in pick],flush=True)
    def climb(b,n,sc,mask=None):
        sg=1.
        for g in range(n):
            q=rng.standard_normal(NP)*SD*sc*sg
            if mask is not None:q*=mask
            else:q*=rng.random(NP//3).repeat(3)<rng.choice([.15,.4,1.])
            j=put(b[1],q);v=f(j)
            if v<b[0]:b=(v,j);sg=min(sg*1.3,1.8)
            else:sg=max(sg*.975,.12)
        return b
    G=hands(own) if os.getenv('GRIP') is None else os.environ['GRIP'];f=lambda j:img(j,tg)+pen(j,G)
    N=int(os.getenv('N','1'));R=[climb((f(t[3]),t[3]),160*N,1.) for t in pick];R.sort(key=lambda t:t[0]);R=[climb(b,250*N,.8) for b in R[:2]];R.sort(key=lambda t:t[0]);b=R[0]
    for rnd in range(2):
        for i in range(5):          # each limb and the head tries quite other places
            m=np.zeros(NP);m[(slice(15,24),slice(24,33),slice(33,42),slice(42,51),slice(9,15))[i]]=1;T=[]
            for _ in range(45 if i!=4 else 25):
                q=np.zeros(NP);w=rng.standard_normal(NP)*m
                if i==4:w[12:15]*=0;q=w*.7
                else:
                    o=15+9*i
                    for e,sc in((0,1.2),(3,1.)):q[o+e:o+e+3]=w[o+e:o+e+3]*sc
                j=put(b[1],q);T.append((f(j),j))
            T.sort(key=lambda t:t[0]);C=[climb(t,45*N,.8,m) for t in T[:3]];C.sort(key=lambda t:t[0])
            if C[0][0]<b[0]:b=C[0]
        b=climb(b,250*N,.6)
    new=img(b[1],tg);np.savez(D/'refit2'/f'{key}.npz',old=old,new=new,full=b[0],**b[1]);print(key,f'{old:.3f} -> {new:.3f} pen {b[0]-new:.3f} (was {pen(own,G):.3f}) grip {G} {time.time()-t0:.0f}s',flush=True)
if __name__=='__main__':
    if args[0]=='time':
        for k_ in ('75_5','72_5'):
            o_=head(J_(k_));A_=aligned(o_);bad=max(abs(np.linalg.norm(q_[a+s]-q_[b+s])-np.linalg.norm(o_[a+s]-o_[b+s])) for q_ in A_ for s in 'LR' for ch in (ARM,LEG) for a,b in ch);print(k_,len(A_),'bone error',bad)
        j=head(J_('75_5'));tg=Q.target('75_5',DIRS);t=time.time();[img(j,tg) for _ in range(5)];print((time.time()-t)/5);j2=put(j,np.zeros(NP));print(max(abs(j2[n]-j[n]).max() for n in j));print({k:(round(pen(head(J_(k)),hands(J_(k))),3),hands(J_(k)),round(img(head(J_(k)),Q.target(k,DIRS)),3)) for k in('54_1','60_3','68_4','75_5','72_7','65_3','110_6','75_11','85_9')})
    else:
        with get_context('fork').Pool(int(os.getenv('JOBS','2'))) as P:P.map(one,args,1)
