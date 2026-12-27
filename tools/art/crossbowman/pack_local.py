"""pack_fig.py FOLDER [CARRIED,..]: packs a figure's renders (FOLDER/out2/ANIM_FRAME.png) with ground shadows into FOLDER/pack/Characters.
Run in the engine's worktree. JOBS=n processes. Any entry that shows the same bank frame may supply its picture."""
import sys,os,struct,zlib,io,contextlib;from pathlib import Path
D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D)]
with contextlib.redirect_stdout(io.StringIO()):from look import *
try:import bpy   # its mathutils
except ImportError:pass
from model import figure,joints
from PIL import ImageDraw
from math import *
from multiprocessing import get_context
OUT=os.getenv('OUT','out3' if (D/'out3').exists() else 'out2')
DROP=set(map(int,filter(None,os.getenv('DROP','').split(','))))   # movements left to the original
CARRIED=set(map(int,sys.argv[2].split(','))) if len(sys.argv)>2 else {118,119,120,121,178,179}
REAL=Path.home()/'.local/share/robinhood-rs/hd/Characters'   # read only: checksums of the original frames
z=dict(np.load(D/'poses.npz'));cam=z['cam'].copy();s35=sin(radians(35))
def shade(v,f,d,U,pad):
    far=300/(300-np.clip(v[:,2],0,150));x,y=v[:,0]*far,v[:,1]*far;t=-d*tau/16;X=(55+pad+cam[1]+x*cos(t)-y*sin(t))*2;Y=(85+pad+cam[2]-(x*sin(t)+y*cos(t))*s35)*2
    im=Image.new('L',(2*U,2*U));g=ImageDraw.Draw(im);p=list(zip(X,Y))
    for q in f:g.polygon([p[i] for i in q],fill=1)
    return np.asarray(im)>0
def new(sheet,d):
    U=sheet.width//16;x,y=d%4*4*U,d//4*4*U
    # Exact 2x2 averages of the painter's binary alpha samples.
    c=np.asarray(sheet.crop((x,y,x+4*U,y+4*U)),dtype='u1')
    s=c[::2,::2].astype('uint16')+c[::2,1::2]+c[1::2,::2]+c[1::2,1::2]
    out=s.astype('f');out[:,:,:3]/=np.maximum(out[:,:,3:]/255,1);out[:,:,3]/=4
    return out
import pickle,time
def work(job):
    (a,k),_=job
    path=D/'packcache'/f'{a}_{k}'
    if path.exists() and path.stat().st_mtime>(D/OUT/f'{a}_{k}.png').stat().st_mtime:
        return pickle.loads(path.read_bytes())
    if time.monotonic()-start>30:return {},[]
    value=compute(job)
    tmp=path.with_suffix('.part')
    tmp.write_bytes(pickle.dumps(value));tmp.replace(path)
    return value
def compute(job):
    from placement import dy
    cam[2]=z["cam"][2]+dy(str(job[0][0]))
    (a,k),L=job;out={};lost=[];sheet=Image.open(D/OUT/f'{a}_{k}.png').convert('RGBA');U=sheet.width//16;p=(U-110)//2;m_=figure(joints(z,f'{a}_{k}'));v=np.array(m_.v,float)
    for d,fr in L:
        n=new(sheet,d);W=2*U;C=np.full((W,W),0x7c0,'<u2');w,h,px=B.decode(fr[0]);old=np.frombuffer(px,np.uint8).reshape(h,w,4)[...,3]
        if a not in CARRIED and (old==110).any():C[shade(v,m_.f,d,U,p)]=0x1f
        q=n[...,:3];c=((q[...,0]*31/255+.5).astype(int)<<11)|((q[...,1]*63/255+.5).astype(int)<<5)|(q[...,2]*31/255+.5).astype(int)
        c[(c==0x7c0)|(c==0x7e0)]=0x7a0;c[c==0x1f]=0x1e;m=n[...,3]>=112;C[m]=c[m]
        X,Y=2*(fr[2]-95+p),2*(fr[3]-65+p);o=np.full((2*h,2*w),0x7c0,'<u2');y1,x1,y2,x2=max(Y,0),max(X,0),min(Y+2*h,W),min(X+2*w,W);o[y1-Y:y2-Y,x1-X:x2-X]=C[y1:y2,x1:x2]
        if a in CARRIED:
            g=np.pad(np.kron(old>200,np.ones((2,2),bool)),2);o[~np.any([np.roll(g,(i,j),(0,1)) for i in range(-2,3) for j in range(-2,3)],0)[2:-2,2:-2]]=0x7c0
        body=(o!=0x7c0)&(o!=0x1f);b0=np.kron(old>200,np.ones((2,2),bool));lost.append((int(m.sum()-body.sum()),(body&b0).sum()/max((body|b0).sum(),1),a,k,d));out[fr[0]]=zlib.compress(o.tobytes(),3)
    return out,lost
where={};miss={}
for a,gs in byid.items():
    for d,g in enumerate(gs[:16]):
        for k,f in enumerate(g['frames']):where.setdefault(f[0],[]).append((a,k,d,f))
jobs={}
for i,L in where.items():
    if DROP and all(e[0] in DROP for e in L):miss[i]=L[0][:3];continue
    e=next((e for e in L if (D/OUT/f'{e[0]}_{e[1]}.png').exists() and f'{e[0]}_{e[1]}' in z),None)
    if B.decode(i) is None or e is None:miss[i]=L[0][:3]
    else:jobs.setdefault(e[:2],[]).append((e[2],e[3]))
print(len(where),'frames in the bank, not made:',len(miss),list(miss.items())[:5],flush=True)
start=time.monotonic();new_={};lost=[]
with get_context('fork').Pool(int(os.environ.get('JOBS',3))) as P:
    for o,l in P.imap_unordered(work,jobs.items()):new_|=o;lost+=l
if len(new_)!=len(where)-len(miss):print('checkpoint',len(new_));sys.exit(0)
lost.sort(reverse=True);print('body pixels cut by the frame box, worst',lost[:6],'median',lost[len(lost)//2][0]);lost.sort(key=lambda l:l[1]);print('overlap with the original, worst',[(round(l[1],2),*l[2:]) for l in lost[:12]],'median',round(lost[len(lost)//2][1],2))
ov={}
for l in lost:ov.setdefault(l[2:4],[]).append(l[1])
(D/'overlap.txt').write_text(''.join(f'{a}_{k} mean {sum(v)/len(v):.2f} worst {min(v):.2f}\n' for (a,k),v in sorted(ov.items(),key=lambda e:sum(e[1])/len(e[1]))))
M=D/'pack/Characters';M.mkdir(parents=True,exist_ok=True);[p.unlink() for p in M.glob('*.rhc')];by={};size=0
for i in new_:by.setdefault(i//128,[]).append(i)
for g,I in by.items():
    real=(REAL/f'{g:05}.rhc').read_bytes();b=bytearray(b'RHCHAR01'+bytes(16*128))
    for i in I:
        src=struct.unpack_from('<4I',real,8+16*(i%128));assert src[3],i;c=new_[i];struct.pack_into('<4I',b,8+16*(i%128),src[0],99,len(b),len(c));b+=c
    (M/f'{g:05}.rhc').write_bytes(b);size+=len(b)
print(len(new_),'packed in',len(by),'files',min(by),max(by),size>>10,'KB')
