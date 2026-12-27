from blades import *
import torch as t
from scipy.ndimage import binary_erosion
t.set_num_threads(2)
T=lambda x:t.as_tensor(np.asarray(x),dtype=t.float32)
U=lambda x:t.nn.functional.normalize(x,dim=-1)
old=np.load(D/'base.npz');rob=np.load(D.parent/'robin/poses_all.npz');sold=np.load(D.parent/'soldier_a/poses.npz');bl=np.load(D/'blades.npz')
names=list(rob['names'][:20]);shape=np.load(D/'shape.npz');L=T(shape['lengths']);W=T(shape['radii'])*T([.94,.89,.91,.9,.87,.9,.9,.9,.98])
def seed(key):
 a,k=map(int,key.split('_'));src=rob
 if a in (143,144,146):src=old;key=f'6_{k if a==143 else 0}'
 elif a in (1,141,142,140,164,165,166,202,203,204,205,206,207,209):src=old;key='3_0'
 elif a==219:key='44_6'
 elif a==169:key=f'122_{min(k,5)}'
 elif a==156:key='54_0' if k>=6 else '10_4'
 elif a==158:key=f'122_{min(k,4)}'
 elif a==10:key=f'10_{k//2}'
 elif a in (52,54,55,57,59,60,61,62,63,64,65,66,67,68,69,70,71,72,75,76,79) and key in sold:src=sold
 elif key not in rob:key=f'{a}_'+str(max([int(i.split('_')[1]) for i in rob if i.startswith(f'{a}_')] or [0]))
 if key not in src:key='3_0';src=old
 j=dict(zip(src['names'],src[key].astype(float)))
 if src is sold:
  j['head']=j['hd'];j['neck']=j['hd']-[0,0,3]
 j['pelvis']=(j['hiL']+j['hiR'])/2;j['chest']=(j['shL']+j['shR'])/2
 p=np.stack([j[n] for n in names])
 if src is not old:
  p[:,2]*=1.1 if src is sold else 1.065
  p[[10,11,18,19],2]+=1.25
 if a in (158,169,165) and (a!=165 or k<=4):
  p[:,:]=seed('41_3')[0] if a!=165 else p
 if a in (207,209):p[[7,15],1]+=10
 if a==206:p[13:16]=[[11,8,46],[12,16,46],[12,19,46]]
 if a in (54,55,57,96) or (a==52 and k>=6):
  p[4:8]=[[-7,3,41],[-13,0,35],[-14,6,29],[-14,8,27]]
 return p,key
def solve(P,blade,flag):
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
 z=U(sh-h);y=U(t.linalg.cross(z,px));sc=h-6*px+2*z;end=sc-4*px-9*y-24*z;j.update(scA=sc,scB=end)
 for q in np.linspace(0,1,7):add(sc+(end-sc)*q,.9,3)
 tip=j['haR']+26*U(blade);j.update(swT=tip,swF=flag[:,None].expand(-1,3))
 if flag.any():
  for q in np.linspace(.11,1,10):add(j['haR']+(tip-j['haR'])*q,.64,2)
 return j,t.stack(B,1),t.stack(R),C
def run(keys):
 tar=[];maps=[];p=[];ends=[];flag=T([armed(key) for key in keys])
 for key in keys:
  p.append(seed(key)[0]);ends.append(bl[key] if key in bl else [[0,0,0],[0,1,1]])
  for v in views(key):
   r,g,b,alpha=v.astype(float).transpose(2,0,1);m=alpha==255
   y,x=np.where(m&~binary_erosion(m));ii=np.linspace(0,len(y)-1,80).astype(int)
   tar.append(np.stack([x[ii]+.5,y[ii]+.5],1))
   maps.append([edt(~m)-edt(m)+.5]+[edt(~(m&c)).clip(max=12) for c in [(r>2*g)&(r>60),(g>=r*.9)&(g>32),(g<42)&(r<48),(r>110)&(g>72)&(b>30)]])
 maps=T(maps);slices=[maps[i::4].contiguous() for i in range(4)];tar=T(tar);p=T(p);ends=T(ends);target=ends[:,1]
 P=p.clone().requires_grad_();blade=(U(ends[:,1]-ends[:,0])*8).requires_grad_()
 opt=t.optim.Adam([P,blade],lr=.36);B0=len(keys)
 for i in range(86):
  if i==55:opt.param_groups[0]['lr']=.16
  if i==75:opt.param_groups[0]['lr']=.06
  j,B,R,C=solve(P,blade,flag);ind=t.arange(i%4,16,4) if i<68 else t.arange(16)
  ix=(t.arange(B0)[:,None]*16+ind).flatten()
  xy=t.einsum('bni,dij->bdnj',B,T(proj)[ind]).flatten(0,1)+T(offset)
  sample=t.nn.functional.grid_sample(slices[i%4] if i<68 else maps,(xy/80-1)[:,:,None],align_corners=False)[:,:,:,0]
  col=sample[:,C,t.arange(len(C))]
  outer=(sample[:,0]+R-.4).relu().square().mean(1)
  dist=(t.cdist(tar[ix],xy)-R).amin(2).relu().square().mean(1)
  J=t.stack([j[n] for n in names],1)
  loss=(outer+dist+.053*col.square().mean(1)).mean()+.003*(J-p).square().mean()+.026*((j['swT']-target).square().sum(1)*flag).mean()
  for s in 'LR':
   for n in ['an','to']:
    loss+=(0 if keys[0].startswith('36_') else .055)*(j[n+s][:,2]-1.88).clamp(max=0).square().mean()
  opt.zero_grad();loss.backward();opt.step()
 j,*_=solve(P,blade,flag)
 for k,key in enumerate(keys):
  print(key,round(float((outer+dist).detach().reshape(B0,-1)[k].mean()),2),flush=True)
  np.savez(D/'raw'/f'{key}.npz',**{n:v[k].detach().numpy() for n,v in j.items()})
if __name__=='__main__':
 for state in [True,False]:
  keys=[key for key in list(ids.values())[24:] if armed(key)==state and not (D/'raw'/f'{key}.npz').exists()]
  for i in range(0,len(keys),14):run(keys[i:i+14])
