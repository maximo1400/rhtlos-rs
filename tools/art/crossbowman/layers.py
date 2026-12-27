from pathlib import Path
import sys,ctypes as ct,numpy as np
from PIL import Image
from model import figure,joints
from palette import C
D=Path(__file__).parent
draw=ct.CDLL(str(D/'raster.so')).draw
names=['bg']+list(C)
lut=np.array([[0,0,0]]+[list(bytes.fromhex(c)) for c in C.values()])
def layers(J):
 m=figure(J)
 polys=[((f[0],f[i],f[i+1]),names.index(k)) for f,k in zip(m.f,m.m) for i in range(1,len(f)-1)]
 tri=np.array([p for p,k in polys],np.int32)
 ids=np.array([k for p,k in polys],np.uint8)
 v=np.array(m.v);a,b,c=v[tri].transpose(1,0,2);n=np.cross(b-a,c-a);n/=np.maximum(1e-8,np.linalg.norm(n,axis=1,keepdims=True))
 dk=np.array(m.d)[tri].mean(1)
 uv=np.zeros((len(v),2),'f')
 for k,vv in m.uv.items():uv[k]=vv
 rad=np.linalg.norm(v[:,:2],axis=1);pad=max(0,int(np.ceil(max(rad.max()-53,(.574*rad-.819*v[:,2]).max()-22,(.574*rad).max()-22, (.574*rad+.819*v[:,2]).max()-84))))
 N=440+8*pad;sheet=Image.new('RGBA',(N*4,N*4))
 for d in range(16):
  h=d*np.pi/8;x=np.cos(h);y=np.sin(h);R=np.array([[x,y,0],[y*.574,-x*.574,-.819],[y*.819,-x*.819,.574]]).T
  p=np.ascontiguousarray((v@R+[55+pad,86.12+pad,0])*[4,4,1],np.float32)
  nn=n@R;nn*=np.sign(nn[:,2:]);l=nn@[-.41,-.48,.78]
  sh=(.35+1.04*l.clip(0)+.27*l.clip(0)**12)*(.51+.49*np.sqrt(nn[:,2]))*(1-.68*dk)
  sh=np.array(sh,'f')
  def layer(pos):
   depth=np.full((N,N),-999,'f');light=np.zeros_like(depth);mat=np.zeros((N,N),'B')
   draw(N,len(ids),*[ct.c_void_p(a.ctypes.data) for a in (pos,tri,sh,ids,depth,light,mat,uv)],names.index("chain"))
   return mat,light
  yield layer(p)[0],pad
