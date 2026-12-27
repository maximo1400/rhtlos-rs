"""Apply the five costume palettes to the shared painter's packed pixels."""
from pack import *
import rhc
from functools import lru_cache
from scipy.ndimage import distance_transform_edt
from layers import names
from palette import C
@lru_cache(100)
def page(g):return (M/f'{g:05}.rhc').read_bytes()
def base(i):
 b=page(i//128)
 crc,t,o,n=struct.unpack_from('<4I',b,8+16*(i%128))
 assert n and t==99
 return b[o:o+n]
from uniforms import ramps
def tables():
 p=np.arange(65536,dtype='H')
 rgb0=np.stack([p>>11,p>>5&63,p&31],1)*np.array([255/31,255/63,255/31],'f')
 lum=(rgb0@[.3,.59,.11]).round().astype(int).clip(0,255)
 tab=np.tile(p,(5,len(names),1))
 for (v,j),r in ramps().items():
  tab[v-1,j]=encode(r[lum][None])[0]
  tab[v-1,j,[31,0x7c0,0x7e0]]=[31,0x7c0,0x7e0]
 return tab
tab=tables()
def convert(k):
 path=D/'painted-cache'/k
 if path.exists() and path.stat().st_mtime>(D/'out3'/(k+'.png')).stat().st_mtime:return
 arr=[]
 for f,mask in zip(frames(k),pickle.loads((D/'tint'/k).read_bytes())):
  i=f[0];c=base(i);w,h,_=B.decode(i);p=np.frombuffer(zlib.decompress(c),'<u2')
  m=np.frombuffer(zlib.decompress(mask),'B').reshape(2*h,2*w)
  gap=(m==0)&~np.isin(p.reshape(m.shape),[31,0x7c0,0x7e0])
  if gap.any() and m.any():
   ix=distance_transform_edt(m==0,return_distances=False,return_indices=True)
   m[gap]=m[tuple(ix[:,gap])]
  arr.append((i,c))
  for j in range(5):arr.append((banks[j+1][i],zlib.compress(tab[j,m.ravel(),p].tobytes(),2)))
 tmp=D/'tmp'/(k+'.var');tmp.write_bytes(pickle.dumps(arr));tmp.replace(path)
from fallback import omit
drop=set(map(int,(D/'drop.txt').read_text().strip().split(',')))
K=[k for k in K if k not in omit]
start=time.monotonic()
for k in K:
 convert(k)
 if time.monotonic()-start>45:break
else:
 save(item for k in K for item in pickle.loads((D/'painted-cache'/k).read_bytes()))
 print('all packed')
print(len(list((D/'painted-cache').iterdir())))
