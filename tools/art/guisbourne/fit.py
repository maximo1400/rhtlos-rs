from look import *
from pathlib import Path
import torch as t
from scipy.ndimage import distance_transform_edt as edt,binary_erosion
t.set_num_threads(2)
D=Path(__file__).parent
z=np.load(D.parent/'robin/poses_all.npz'); names=list(z['names'][:20]);cam=z['cam']
jobs=['3_'+str(i) for i in range(4)]+['6_'+str(i) for i in range(22)]
T=lambda x:t.as_tensor(np.array(x),dtype=t.float32)
p=T([z[j][:20] for j in jobs]);p[:,:,2]*=1.06
p[:,0]=p[:,[8,16]].mean(1);p[:,1]=p[:,[4,12]].mean(1)
for i,s in [(4,-1),(12,1)]:
 p[:,i:i+4,0]+=s*T([.7,3,3,3])
 p[:,i+4:i+8,2]+=T([1,0,1.6,1.6])
 p[:4,i:i+8]=T([[7.5*s,0,46],[13*s,-1,36],[7*s,3,31],[5*s,4,30],[3*s,0,30],[3.6*s,0,17],[4*s,0,2],[7*s,6,2]])
p[:4,0:2]=T([[0,0,30],[0,0,46]])
p[:,3]=p[:,1]+T([0,3,7])
p[:,2]=p[:,3]-T([0,2,4])
tar=[];maps=[]
for job in jobs:
 a,k=map(int,job.split('_'))
 for d in range(16):
  v=cell(byid[a][d]['frames'][k])[0];r,g,b,al=v.astype(float).transpose(2,0,1);m=al==255
  y,x=np.where(m&~binary_erosion(m));ii=np.linspace(0,len(y)-1,112).astype(int)
  tar.append(np.stack([x[ii]-54.5,y[ii]-84.5],1))
  maps.append([edt(~m)-edt(m)+.5]+[edt(~(m&c)).clip(max=12) for c in [(r>2*g)&(r>65),(g>=r*.93)&(g>34),(g<42)&(r<48),(r>110)&(g>72)&(b>30)]])
maps=T(maps);tar=T(tar)
a=np.arange(16)*np.pi/8;c=np.cos(a);s=np.sin(a);u=np.ones_like(c)
proj=T(np.stack([np.stack([c,s,0*u],1),np.stack([s*.573576,-c*.573576,-u*.819152],1)],2))
U=lambda x:t.nn.functional.normalize(x,dim=-1)
L0=T([6.2,15,13,15,7,10,8,3,16,7.2]);W0=T([6.2,4.6,3.15,2.65,1.95,2.05,1.65,1.85,1.52])
L=L0.clone().requires_grad_();W=W0.clone().requires_grad_();P=p.clone().requires_grad_()
def solve():
 j={};v=P.unbind(1);h=v[0];sh=h+L[8]*U(v[1]-h);x=U(v[12]-v[4]);px=U(v[16]-v[8]);hd=sh+L[9]*U(v[3]-v[1])
 j.update(pelvis=h,chest=sh,head=hd,neck=sh+.46*(hd-sh));B=[];R=[];C=[]
 def add(pt,rad,col):B.append(pt);R.append(rad+W[0]*0);C.append(col)
 add(hd,W[2],3);add(hd+T([0,1.9,-1.2]),2.2,4);add(hd-T([0,2,3]),2.9,3)
 for i,sg in [(4,-1),(12,1)]:
  side='L' if i==4 else 'R'
  for start,center,ax,idx,seq in [(i,sh,x,1,[5,6,7]),(i+4,h,px,0,[2,3,4])]:
   pt=center+sg*ax*L[idx]/2;j[names[start]]=pt
   for l,ix in enumerate(seq):
    pt=pt+L[ix]*U(v[start+l+1]-v[start+l]);j[names[start+l+1]]=pt
  a,e,w,f,b,k,r,o=[j[n+side] for n in ['sh','el','wr','ha','hi','kn','an','to']]
  for q in [0,.32,.65,1]:add(a+(e-a)*q,W[3] if q<.4 else W[4],2)
  for q in [.3,.62,.95]:add(e+(w-e)*q,W[4]*(1-.18*q),2 if q<.6 else 1)
  add(f,W[8],1)
  for q in [.2,.5,.75,1]:add(b+(k-b)*q,W[5],2 if q>.45 else 1)
  for q in [.24,.42,.66,.9]:add(k+(r-k)*q,W[7] if q>.35 else W[6],1 if q>.35 else 2)
  for q in [0,.36,.7,1]:add(r+(o-r)*q,W[7]*(1-.47*q*q),1)
  for q in [-.29,0,.31,.65,.91]:
   add(h+(sh-h)*q+sg*(px*(1-q)+x*q)*(W[0]-W[1]+(.9 if q>.5 else 0)),W[1]-(.6 if q==.31 else 0),1)
 sc=h-6*px+T([0,0,2]);end=sc-4*px+T([0,-9,-24]);j.update(scA=sc,scB=end)
 for q in np.linspace(0,1,8):add(sc+(end-sc)*q,.85,3)
 return j,t.stack(B,1),t.stack(R),C
opt=t.optim.Adam([{'params':[P],'lr':.19},{'params':[L,W],'lr':.036}])
for step in range(151):
 if step==94:
  np.savez(D/'shape.npz',lengths=L.detach(),radii=W.detach());opt.param_groups[1]['lr']=0
 if step==120:opt.param_groups[0]['lr']=.06
 j,B,R,C=solve();xy=t.einsum('bni,dij->bdnj',B,proj).flatten(0,1)+T(cam[1:])
 sample=t.nn.functional.grid_sample(maps,((xy+T([55,85]))/55-1)[:,:,None],align_corners=False)[:,:,:,0]
 col=sample[:,C,t.arange(len(C))]
 outer=(sample[:,0]+R-.45).relu().square().mean()
 dist=(t.cdist(tar,xy)-R).amin(2).relu().square().mean()
 J=t.stack([j[n] for n in names],1);walk=J[4:]
 sm=(walk.roll(1,0)+walk.roll(-1,0)-2*walk).square().mean()
 loss=outer+dist+.055*col.square().mean()+.018*(L-L0).square().sum()+.09*(W-W0).square().sum()+.005*(J-p).square().mean()+.19*sm+.04*J[:4].var(0).mean()
 for side in 'LR':
  r=j['an'+side];o=j['to'+side]
  loss=loss+.13*((r[:,2]-2).clamp(max=0).square()+(o[:,2]-1.45).clamp(max=0).square()).mean()+.03*(r[:4,2]-2).square().mean()
 opt.zero_grad();loss.backward();opt.step()
 if step%25==0:print(step,float(loss.detach()),L.detach().numpy().round(2),W.detach().numpy().round(2),flush=True)
j,*_=solve()
np.savez(D/'fit.npz',names=list(j),cam=cam,**dict(zip(jobs,t.stack(list(j.values()),1).detach().numpy())))
