from index import *
from scipy.ndimage import distance_transform_edt as edt,maximum_filter
ang=np.arange(16)*np.pi/8;c=np.cos(ang);s=np.sin(ang);u=np.ones_like(c)
proj=np.stack([np.stack([c,s,0*u],1),np.stack([s*.573576,-c*.573576,-u*.819152],1)],2)
cam=np.load(D/'base.npz')['cam'];offset=np.array([80,104])+cam[1:]
def views(key):
 a,k=map(int,key.split('_'));return np.stack([cell(byid[a][d]['frames'][k],70,46,160,160)[0] for d in range(16)])
def armed(key):
 a,k=map(int,key.split('_'));return (a==52 and k>=4) or 54<=a<=103 or a in (104,107,109,110) and k<({104:5,107:6,109:1,110:4}[a]) or a==156 and k>=6
def blade(v):
 r,g,b,alpha=v.astype(float).transpose(3,0,1,2);m=alpha==255
 thin=np.array([edt(o)<=1.05 for o in m])&m&(g>42)&(g>=r*.87)&(b>g*.77)
 valid=maximum_filter(m,(1,3,3));silver=maximum_filter(thin,(1,3,3))
 points=[]
 for d in np.argsort(-thin.sum((1,2)))[:5]:
  y,x=np.where(thin[d]);a=(np.stack([x,y],1)+.5-offset)@proj[d].T
  ray=np.cross(*proj[d].T);points.append((a[:,None]+np.arange(-59,74,1.25)[None,:,None]*ray).reshape(-1,3))
 p=np.vstack(points);p=p[(p[:,2]>-2)&(p[:,2]<90)]
 score=np.zeros(len(p))
 for i,R in enumerate(proj):
  x,y=(p@R+offset).astype(int).clip(0,159).T;score+=silver[i,y,x]*1.-(~valid[i,y,x])*2.
 if not len(p):return np.zeros((2,3))
 p=p[score>=max(2,score.max()-5)]
 if len(p)<3:return np.zeros((2,3))
 rng=np.random.default_rng(1);a,b=p[rng.integers(len(p),size=(2,160))];d=b-a;d/=np.maximum(np.linalg.norm(d,axis=1,keepdims=True),.001)
 err=np.linalg.norm(np.cross(p[None]-a[:,None],d[:,None]),axis=2);ix=(err<1.6).sum(1).argmax();p=p[err[ix]<1.6];mid=p.mean(0);u=np.linalg.svd(p-mid,full_matrices=False)[2][0];q=(p-mid)@u;ends=mid+np.percentile(q,[1,99])[:,None]*u
 if np.linalg.norm(ends[0]-[0,0,31])>np.linalg.norm(ends[1]-[0,0,31]):ends=ends[::-1]
 return ends
if __name__=='__main__':
 res={}
 for key in ids.values():
  if armed(key):
   e=blade(views(key));res[key]=e;print(key,e.round(1).flatten(),round(np.linalg.norm(e[1]-e[0]),1),flush=True)
   if len(res)%12==0:np.savez(D/'blades.npz',**res)
 np.savez(D/'blades.npz',**res)
