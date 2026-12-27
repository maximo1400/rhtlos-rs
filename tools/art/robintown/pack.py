"""pack.py ANIM... : add the baked frames of these animations to remade/Characters (the folder the game reads as <data_dir>/remade)."""
import sys,os,struct,zlib;sys.path[:0]=['tools',str(__import__('pathlib').Path(__file__).parent)]
from cmp2 import *;from shadow import verts,shade;import rhc
REAL=Path.home()/'.local/share/robinhood-rs/hd'  # only for the checksums of the original frames
CARRIED={118,119,120,121,178,179}
def frame(job):
    a,k,ids=job;v,f=verts(a,k);out={};lost=[]
    for d in range(16):
        fr=byid[a][d]['frames'][k]
        if fr[0] not in ids: continue
        n=new(a,k,d);W_=n.shape[0];p_=(W_//2-110)//2;sh=shade(v,f,d,0,0,2,W_//2,p_);C=np.full((W_,W_),0x7c0,'<u2');
        w,h,px=B.decode(fr[0]);old=np.frombuffer(px,np.uint8).reshape(h,w,4)[...,3]
        if a not in CARRIED and (old==110).any(): C[sh]=0x1f   # some frames have no shadow (on a ladder, on a shoulder)
        q=n[...,:3];c=((q[...,0]*31/255+.5).astype(int)<<11)|((q[...,1]*63/255+.5).astype(int)<<5)|(q[...,2]*31/255+.5).astype(int)
        c[c==0x7c0]=0x7a0;c[c==0x7e0]=0x7a0;c[c==0x1f]=0x1e
        m=n[...,3]>=112;C[m]=c[m]
        X,Y=2*(fr[2]-95+p_),2*(fr[3]-65+p_);o=np.full((2*h,2*w),0x7c0,'<u2')
        y1,x1,y2,x2=max(Y,0),max(X,0),min(Y+2*h,W_),min(X+2*w,W_);o[y1-Y:y2-Y,x1-X:x2-X]=C[y1:y2,x1:x2]
        if a in CARRIED:   # cut out as the original where the one who carries him covers him, one pixel looser
            big=np.kron(old>200,np.ones((2,2),bool));q_=np.pad(big,2);o[~np.any([np.roll(q_,(i,j),(0,1)) for i in range(-2,3) for j in range(-2,3)],0)[2:-2,2:-2]]=0x7c0
        lost.append((int(m.sum()-((o!=0x7c0)&(o!=0x1f)).sum()),a,k,d));out[fr[0]]=o.tobytes()
    return out,lost
new_={};lost=[];jobs=[];seen=set()
for a in map(int,sys.argv[1:]):
    for k in range(len(byid[a][0]['frames'])):
        ids={byid[a][d]['frames'][k][0] for d in range(16)}-seen;seen|=ids
        if ids and (D/'out2'/f'{a}_{k}.png').exists(): jobs.append((a,k,ids))
        elif ids: print('no render',a,k)
from multiprocessing import get_context
with get_context('fork').Pool(int(os.environ.get('JOBS',2))) as P:
    for o,l in P.imap_unordered(frame,jobs): new_|=o;lost+=l
lost.sort(reverse=True);print(len(new_),'frames; body pixels cut by the frame box, worst',lost[:5],'median',lost[len(lost)//2][0])
by={}
for i in new_: by.setdefault(i//128,[]).append(i)
HEAD=8+16*128
def write(p,g,old,keep):
    """The new frames of group g, and those of `old` that `keep` allows."""
    E=[list(struct.unpack_from('<4I',old,8+16*j)) for j in range(128)] if old else [[0]*4]*128
    real=(REAL/'Characters'/f'{g:05}.rhc').read_bytes();b=bytearray(b'RHCHAR01'+bytes(16*128))
    for j,e in enumerate(E):
        i=g*128+j;src=struct.unpack_from('<4I',real,8+16*j)
        if i in new_: assert src[3],i;z_=zlib.compress(new_[i],9);crc,tag=src[0],99
        elif e[3] and keep: z_=old[e[2]:e[2]+e[3]];crc,tag=e[:2]
        else: continue
        struct.pack_into('<4I',b,8+16*j,crc,tag,len(b),len(z_));b+=z_
    if p.is_symlink(): p.unlink()
    p.write_bytes(b);return len(b)
# Only his frames, as the game wants them in <data_dir>/remade.
M=D/'remade';(M/'Characters').mkdir(parents=True,exist_ok=True);n=0
for g in by:
    p=M/'Characters'/f'{g:05}.rhc';n+=write(p,g,p.read_bytes() if p.exists() else b'',True)
print('files',len(by),n//1024,'KB')
