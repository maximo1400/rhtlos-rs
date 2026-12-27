"""pack.py [ids...] : the baked pictures (all, or these) of all six colourings into pack/Characters, the folder the game reads as <data_dir>/remade."""
import sys,os,struct,zlib;from pathlib import Path;D=Path(__file__).parent;sys.path[:0]=['tools',str(D)]
from sl import *;from shadow import verts,shade
REAL=Path.home()/'.local/share/robinhood-rs/hd'  # only for the checksums of the original frames
CARRIED={118,119,120,121,178,179};VS=range(6);GR=[groups(v) for v in VS]
def new(v,a,k,im,d):
    q=2;U=im.width//16;x,y=d%4*2*U*q,d//4*2*U*q;c=np.asarray(im.crop((x,y,x+2*U*q,y+2*U*q))).astype(float);al=c[...,3:]/255;h=lambda v:v.reshape(2*U,q,2*U,q,-1).mean((1,3));A=h(al);return np.dstack([h(c[...,:3]*al)/np.maximum(A,1e-6),A*255]).clip(0,255)
def frame(job):
    a,k=job;vv,f=verts(a,k);out={};lost=[]
    ims=[Image.open(D/f'out_A0{v}'/f'{a}_{k}.png').convert('RGBA') for v in VS]
    for d in range(16):
        sh=None
        for v in VS:
            fr=GR[v][a][d]['frames'][k];n=new(v,a,k,ims[v],d);W=n.shape[0];p_=(W//2-110)//2;C=np.full((W,W),0x7c0,'<u2')
            if sh is None: sh=shade(vv,f,d,0,0,2,W//2,p_)
            w,h,px=B.decode(fr[0]);old=np.frombuffer(px,np.uint8).reshape(h,w,4)[...,3]
            if a not in CARRIED and ((old>0)&(old<255)).any(): C[sh]=0x1f   # some frames have no shadow (on a ladder, on a shoulder)
            q=n[...,:3];c=((q[...,0]*31/255+.5).astype(int)<<11)|((q[...,1]*63/255+.5).astype(int)<<5)|(q[...,2]*31/255+.5).astype(int)
            c[c==0x7c0]=0x7a0;c[c==0x7e0]=0x7a0;c[c==0x1f]=0x1e
            m=n[...,3]>=112;C[m]=c[m]
            X,Y=2*(fr[2]-95+p_),2*(fr[3]-65+p_);o=np.full((2*h,2*w),0x7c0,'<u2')
            y1,x1,y2,x2=max(Y,0),max(X,0),min(Y+2*h,W),min(X+2*w,W);o[y1-Y:y2-Y,x1-X:x2-X]=C[y1:y2,x1:x2]
            if a in CARRIED:   # cut out as the original where the one who carries him covers him, one pixel looser
                big=np.kron(old>200,np.ones((2,2),bool));q_=np.pad(big,2);o[~np.any([np.roll(q_,(i,j),(0,1)) for i in range(-2,3) for j in range(-2,3)],0)[2:-2,2:-2]]=0x7c0
            if v==0: lost.append((int(m.sum()-((o!=0x7c0)&(o!=0x1f)).sum()),a,k,d))
            out[fr[0]]=zlib.compress(o.tobytes(),9)
    return out,lost
if __name__=='__main__':
    want=set(map(int,sys.argv[1:]));jobs=[]
    for a,k,i in np.load(D/'all/key.npy').tolist():
        if want and i not in want: continue
        if all((D/f'out_A0{v}'/f'{a}_{k}.png').exists() for v in VS): jobs.append((a,k))
        else: print('no render',a,k)
    new_={};lost=[]
    from multiprocessing import get_context
    with get_context('fork').Pool(int(os.environ.get('JOBS',2))) as P:
        for o,l in P.imap_unordered(frame,jobs): new_|=o;lost+=l
    lost.sort(reverse=True);print(len(new_),'frames; body pixels cut by the frame box, worst',lost[:8],'median',lost[len(lost)//2][0])
    by={}
    for i in new_: by.setdefault(i//128,[]).append(i)
    def write(p,g,old):
        E=[list(struct.unpack_from('<4I',old,8+16*j)) for j in range(128)] if old else [[0]*4]*128
        real=(REAL/'Characters'/f'{g:05}.rhc').read_bytes();b=bytearray(b'RHCHAR01'+bytes(16*128))
        for j,e in enumerate(E):
            i=g*128+j;src=struct.unpack_from('<4I',real,8+16*j)
            if i in new_: assert src[3],i;z_=new_[i];crc,tag=src[0],99
            elif e[3]: z_=old[e[2]:e[2]+e[3]];crc,tag=e[:2]
            else: continue
            struct.pack_into('<4I',b,8+16*j,crc,tag,len(b),len(z_));b+=z_
        p.write_bytes(b);return len(b)
    M=D/'pack'/'Characters';M.mkdir(parents=True,exist_ok=True);n=0
    for g in by: p=M/f'{g:05}.rhc';n+=write(p,g,p.read_bytes() if p.exists() else b'')
    print('files',len(by),n//1024,'KB')
