"""Retain the shared painter's exact material buffer for the five other uniforms."""
import sys,time,os,pickle,zlib
from pathlib import Path
D=Path(__file__).resolve().parent
sys.path.insert(0,str(D.parent/'people'))
sys.argv=[sys.argv[0],str(D)]
import paint as p,judge
from pack import frames,K,np,Image
from layers import names
from multiprocessing import get_context
from placement import dy
basecam=p.cam.copy()
tones=p.tones
def record(key,pad):
 result=tones(key,pad)
 L,materials,W=result
 lut=np.array([names.index(t) for t in materials]+[0],'B')
 masks=[]
 for (I,T,y,x),f in zip(L,frames(key)):
  w,h,_=judge.B.decode(f[0])
  left=4*(f[2]-95+pad)-x;top=4*(f[3]-65+pad)-y
  mat=np.asarray(Image.fromarray(lut[T]).crop((left,top,left+4*w,top+4*h)))
  masks.append(zlib.compress(mat.reshape(2*h,2,2*w,2).max((1,3)).tobytes(),1))
 (D/'tint'/key).write_bytes(pickle.dumps(masks))
 return result
p.tones=record
def one(k):
 if time.monotonic()-start>1500:return
 q=D/'results'/k
 if q.exists():return
 p.cam=basecam.copy();p.cam[2]+=dy(k)
 p.one(k)
 a,b,k=judge.one(k)
 q.write_text(f'{k} {a:.6f} {b:.6f}\n')
start=time.monotonic()
keys=list(dict.fromkeys(['35_10','40_2','61_5','87_3','55_0','158_2','0_0','0_1','0_2','0_3','1_1','1_2','1_3','5_1','41_6','36_3','44_3','169_3','164_6','207_3','209_1','165_6']+(D/'keys').read_text().split()+K))
assert set(keys)==set(K)
from fallback import omit
keys=[k for k in keys if k not in omit]
if os.getenv('TEST'):keys=['0_0']
with get_context('fork').Pool(int(os.getenv("JOBS","2"))) as pool:pool.map(one,keys,1)
