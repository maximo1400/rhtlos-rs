from pack import *
from rhc import rgba
from functools import lru_cache
@lru_cache(8)
def files(g):
 name=f'{g:05}.rhc'
 return (M/name).read_bytes(),(REAL/name).read_bytes()
def read(i,w,h):
 b,src=files(i//128);off=8+16*(i%128)
 crc,t,o,n=struct.unpack_from('<4I',b,off)
 assert b[:8]==b'RHCHAR01' and t==99 and n and crc==struct.unpack_from('<I',src,off)[0]
 p=np.frombuffer(zlib.decompress(b[o:o+n]),'<u2')
 assert len(p)==4*w*h
 return p
im=Image.new('RGB',(4*540,6*265),(119,132,108))
sizes={}
from fallback import omit
drop=set(map(int,(D/'drop.txt').read_text().strip().split(',')))
for v,bank in enumerate(banks):
 seen=set()
 for k in K:
  for d,f in enumerate(frames(k)):
   i=bank[f[0]]
   if k in omit:
    path=M/f'{i//128:05}.rhc'
    if path.exists():assert struct.unpack_from('<4I',files(i//128)[0],8+16*(i%128))[3]==0
    continue
   if f[0] not in sizes:sizes[f[0]]=B.decode(f[0])[:2]
   w,h=sizes[f[0]];p=read(i,w,h);seen.add(i)
   if k=='0_0' and d in (8,4,0,12):
    w,h,px=B.decode(i);x=[8,4,0,12].index(d)*540;y=v*265
    a=Image.frombytes('RGBA',(w,h),bytes(px));b=Image.fromarray(rgba(p,2*w,2*h))
    for j,q in enumerate((a,b)):
     q=q.resize((5*w,5*h),0);im.paste(q,(x+270*j+135-5*w//2,y+132-5*h//2),q)
 print(v,len(seen),flush=True)
im.save(D/'variants.png')
