from look import *
from pathlib import Path
import struct,zlib,os,json,pickle,time
from concurrent.futures import ThreadPoolExecutor
D=Path(__file__).parent;M=D/'pack/Characters'
REAL=Path.home()/'.local/share/robinhood-rs/hd/Characters'
A=json.load(open(D/'aliases.json'));K=list(dict.fromkeys(A.values()))
banks=[]
for i in range(6):
 gs=read_rhs(DATA_DIR/'Characters'/f'Crossbowman{i:02}.rhs')[0]['groups']
 banks.append({p[0]:q[0] for g,h in zip(G,gs) for p,q in zip(g['frames'],h['frames'])})
def frames(k):
 a,t=map(int,k.split('_'));return [g['frames'][t] for g in byid[a]]
def encode(q):
 r,g,b=q.astype('f').transpose(2,0,1)
 c=((r*31/255+.5).astype('H')<<11)|((g*63/255+.5).astype('H')<<5)|(b*31/255+.5).astype('H')
 c[(c==0x7c0)|(c==0x7e0)]=0x7a0;c[c==31]=30
 return c
def work(k):
 path=D/'cache'/k
 src=D/'out2'/(k+'.png')
 if not (os.getenv("CARRIED") and k.startswith(("118_","120_"))) and path.exists() and path.stat().st_mtime>src.stat().st_mtime:return
 sheet=Image.open(src);u=sheet.width//4;p=(u//4-110)//2;out=[]
 for d,f in enumerate(frames(k)):
  w,h,px=B.decode(f[0]);old=np.frombuffer(px,'B').reshape(h,w,4)[:,:,3]
  X=d%4*u+4*(f[2]-95+p);Y=d//4*u+4*(f[3]-65+p)
  pix=np.asarray(sheet.crop((X,Y,X+w*4,Y+h*4)))
  def sum4(a):return a.reshape(h*2,2,w*2,2,-1).sum((1,3),dtype='f')
  mask=pix[:,:,3:]==255;den=sum4(mask);m=den[:,:,0]>=2
  col=encode(sum4(pix[:,:,:3]*mask)/np.maximum(den,1))
  bg=np.full(m.shape,0x7c0,'H')
  if int(k.split('_')[0]) not in (118,119,120,121,178,179) and (old==110).any():bg[sum4(pix[:,:,3]==110)[:,:,0]>=2]=31
  bg[m]=col[m];ref=(old>200).repeat(2,0).repeat(2,1)
  if int(k.split("_")[0]) in (118,119,120,121,178,179):
   cut=np.asarray(Image.fromarray(ref).convert("L").filter(__import__("PIL.ImageFilter",fromlist=["MaxFilter"]).MaxFilter(5)))>0
   bg[~cut]=0x7c0;m=m&cut
  score=(m&ref).sum()/max(1,(m|ref).sum())
  out.append((f[0],score,zlib.compress(bg.tobytes(),3)))
 tmp=D/'tmp'/(k+'.part');tmp.write_bytes(pickle.dumps(out));tmp.replace(path)
def save(items):
 groups={}
 for i,c in items:groups.setdefault(i//128,{})[i]=c
 for g,values in groups.items():
  real=(REAL/f'{g:05}.rhc').read_bytes();b=bytearray(b'RHCHAR01'+bytes(16*128))
  for i,c in values.items():
   off=8+16*(i%128);src=struct.unpack_from('<4I',real,off);assert src[3]
   struct.pack_into('<4I',b,off,src[0],99,len(b),len(c));b+=c
  (M/f'{g:05}.rhc').write_bytes(b)
def build():
 data={k:pickle.loads((D/'cache'/k).read_bytes()) for k in K}
 save((i,c) for arr in data.values() for i,s,c in arr)
 scores=sorted((np.mean([s for i,s,c in v]),k,np.argmin([s for i,s,c in v])) for k,v in data.items())
 (D/'overlap.txt').write_text(''.join(f'{k}:{d} {s:.4f}\n' for s,k,d in scores))
if __name__=='__main__':
 start=time.monotonic()
 for k in K:
  work(k)
  if time.monotonic()-start>44:break
 print(len(list((D/'cache').iterdir())),flush=True)
 if all((D/'cache'/k).exists() for k in K):build()
