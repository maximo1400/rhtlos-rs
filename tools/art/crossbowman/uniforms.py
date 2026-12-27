"""The five other uniforms: per material, how the originals' own colours turn from the first uniform into each other one (paired pixels), applied to our painted first uniform."""
from collections import defaultdict
from pack import *
from layers import names
def paired():
 s=defaultdict(list)
 for k in ['0_0','0_1','0_2','0_3','6_4','6_8','6_12','6_17']:
  for f,mask in zip(frames(k),pickle.loads((D/'tint'/A[k]).read_bytes())):
   w,h,p0=B.decode(f[0]);o=np.frombuffer(p0,'B').reshape(h,w,4)
   a=np.frombuffer(zlib.decompress(mask),'B').reshape(h,2,w,2).transpose(0,2,1,3).reshape(h,w,4)
   for v in range(1,6):
    q=np.frombuffer(B.decode(banks[v][f[0]])[2],'B').reshape(h,w,4)
    for j in np.unique(a):
     if j==0:continue
     ok=((a==j).sum(2)>=2)&(o[:,:,3]>200)&(q[:,:,3]>200)
     if ok.any():s[v,j].append(np.c_[o[ok,:3],q[ok,:3]])
 return s
if __name__=='__main__':
 s=paired()
 for (v,j),b in sorted(s.items()):
  b=np.concatenate(b).astype(float);print(v,names[j],len(b),b[:,:3].mean(0).astype(int),b[:,3:].mean(0).astype(int),'same %.2f'%(abs(b[:,:3]-b[:,3:]).max(1)<6).mean())
SAME={'hand','skin','eye','wood','limb','steel','string','brass','ridge','gap'}
def ramps():
 """(uniform, material) -> colour for luminance 0..255 of the first uniform"""
 s=paired();out={};x=np.arange(256)
 like={'greave':'plate','lining':'hauberk','brim':'helm','stud':'plate','front':'mantle','border':'chain','tab':'hauberk'}
 for v in range(1,6):
  for j,n in enumerate(names):
   if j==0 or n in SAME:continue
   b=s.get((v,j))
   if not b or sum(map(len,b))<150:
    if n not in like or (v,names.index(like[n])) not in s:continue
    b=s[v,names.index(like[n])]
   b=np.concatenate(b).astype(float);r,g,l=b[:,0],b[:,1],b[:,:3]@[.3,.59,.11]
   ok=(b[:,2]>=r-6) if n in('leg','mail','trim') else (r-b[:,2]<52)      # the cloth is blue, the rest grey: leaves out bow and skin
   if ok.sum()<120:ok=l>=0
   b,l=b[ok],l[ok];X=[];Y=[]
   for lo in range(0,256,16):
    e=(l>=lo)&(l<lo+16)
    if e.sum()>=12:X.append(l[e].mean());Y.append(np.median(b[e,3:],0))
   if len(X)<2:continue
   X=np.r_[0,X];Y=np.r_[[np.array(Y[0])*.3],Y]
   if X[-1]<250:X=np.r_[X,255];Y=np.r_[Y,[np.minimum(255,Y[-1]*255/max(X[-2],1)*.8+.2*Y[-1])]]
   out[v,j]=np.stack([np.interp(x,X,Y[:,c]) for c in range(3)],1)
 return out
