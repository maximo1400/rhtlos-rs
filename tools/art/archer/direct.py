"""Paint and pack six Archer banks. Run with blender/bin/python direct.py FOLDER."""
import sys,os,struct,zlib,io,contextlib;from pathlib import Path
D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D)]
with contextlib.redirect_stdout(io.StringIO()):from look import *
try:import bpy   # its mathutils
except ImportError:pass
from model import figure,joints
from PIL import ImageDraw
from math import *
from multiprocessing import get_context
CARRIED=set(map(int,sys.argv[2].split(','))) if len(sys.argv)>2 else {118,119,120,121,178,179}
REAL=Path.home()/'.local/share/robinhood-rs/hd/Characters'   # read only: checksums of the original frames
z=dict(np.load(D/'poses.npz'));cam=z['cam'];s35=sin(radians(35))
def shade(v,f,d,U,pad):
    far=300/(300-np.clip(v[:,2],0,150));x,y=v[:,0]*far,v[:,1]*far;t=-d*tau/16;X=(55+pad+cam[1]+x*cos(t)-y*sin(t))*2;Y=(85+pad+cam[2]-(x*sin(t)+y*cos(t))*s35)*2
    im=Image.new('L',(2*U,2*U));g=ImageDraw.Draw(im);p=list(zip(X,Y))
    for q in f:g.polygon([p[i] for i in q],fill=1)
    return np.asarray(im)>0
# Reuse the identical coverage and geometry for all six Archer colourings.
from palette import VAR
sys.path.insert(0,str(D.parent/'people'))
import paint,functools,pickle,hashlib
paint.tones=functools.lru_cache(1)(paint.tones)
paths=[(D if not v else D/f'paint{v}')/'tones.npz' for v in range(6)]
luts=[dict(np.load(path)) for path in paths]
digest=hashlib.sha256()
for path in paths+[D/f for f in ('direct.py','rim.txt','model.py','palette.py','colors.py')]+[Path(paint.__file__),D.parent/'people/gbuf.so']:
    digest.update(path.read_bytes())
cache=D/'finalcache'/digest.hexdigest()[:16];cache.mkdir(exist_ok=True,parents=True)
banks=[]
for v in range(6):
    gs={}
    for g in read_rhs(DATA_DIR/'Characters'/f'Archer{v:02}.rhs')[0]['groups']:gs.setdefault(g['flags'],[]).append(g)
    banks.append(gs)
def new(sheet,d):
    L,names,W=sheet
    I,T,y0,x0=L[d]; yy,xx=np.nonzero(T>=0); mats=T[yy,xx];val=I[yy,xx]
    pos=((yy+y0)//2)*(W//2)+(xx+x0)//2
    ids,inv,counts=np.unique(pos,return_inverse=True,return_counts=True)
    keep=counts>=2
    m=np.zeros((W//2,W//2),bool);m.flat[ids[keep]]=True
    rgb=np.zeros((6,len(yy),3),np.uint8)
    for mat,n in enumerate(names):
        ix=np.flatnonzero(mats==mat)
        if not len(ix):continue
        for v,lut in enumerate(luts):
            if n+'_k' in lut:knots=lut[n+'_k'];col=lut[n+'_c']
            else:paint.C=VAR[v];knots=np.linspace(0,1,33);col=paint.ramp(n)
            for j in range(3):rgb[v,ix,j]=np.interp(val[ix],knots,col[:,j]).clip(0,255)
    q=np.array([[np.bincount(inv,weights=rgb[v,:,j])[keep]/counts[keep] for j in range(3)] for v in range(6)]).transpose(0,2,1)
    c=((q[...,0]*31/255+.5).astype(int)<<11)|((q[...,1]*63/255+.5).astype(int)<<5)|(q[...,2]*31/255+.5).astype(int)
    c[(c==0x7c0)|(c==0x7e0)]=0x7a0;c[c==0x1f]=0x1e
    return m,c
def work(job):
    (a,k),L=job;out={};lost=[];key=f'{a}_{k}'
    dest=cache/(key+'-'+hashlib.sha256(z[key].tobytes()+cam.tobytes()).hexdigest()[:16]+'.bin')
    if dest.exists() and (D/'out3'/(key+'.png')).exists():return pickle.loads(dest.read_bytes())
    p=paint.room(key);U=110+2*p
    paint.C=VAR[0];sheet=paint.tones(key,p)
    tmp=D/'out3'/(key+'.tmp.png');paint.paint(key,tmp,p);tmp.replace(D/'out3'/(key+'.png'))
    m_=figure(joints(z,key));v=np.array(m_.v,float)
    for d,fr in L:
        m,c=new(sheet,d);W=2*U;C=np.full((W,W),0x7c0,'<u2');w,h,px=B.decode(fr[0]);old=np.frombuffer(px,np.uint8).reshape(h,w,4)[...,3]
        if a not in CARRIED and (old==110).any():C[shade(v,m_.f,d,U,p)]=0x1f
        C[m]=c[0]
        X,Y=2*(fr[2]-95+p),2*(fr[3]-65+p);o=np.full((2*h,2*w),0x7c0,'<u2');y1,x1,y2,x2=max(Y,0),max(X,0),min(Y+2*h,W),min(X+2*w,W);o[y1-Y:y2-Y,x1-X:x2-X]=C[y1:y2,x1:x2]
        if a in CARRIED:
            g=np.pad(np.kron(old>200,np.ones((2,2),bool)),2);o[~np.any([np.roll(g,(i,j),(0,1)) for i in range(-2,3) for j in range(-2,3)],0)[2:-2,2:-2]]=0x7c0
        body=(o!=0x7c0)&(o!=0x1f);b0=np.kron(old>200,np.ones((2,2),bool));lost.append((int(m.sum()-body.sum()),(body&b0).sum()/max((body|b0).sum(),1),a,k,d)); 
        # Map surviving body samples to their original downsample indices.
        yy,xx=np.nonzero(m);yy-=Y;xx-=X
        keep=(yy>=0)&(yy<2*h)&(xx>=0)&(xx<2*w)
        if a in CARRIED:keep[keep]=body[yy[keep],xx[keep]]
        for variant,bank in enumerate(banks):
            f=bank[a][d]['frames'][k];idx=f[0]
            assert f[2:4]==fr[2:4] and B.frames[idx][:2]==(w,h),(variant,a,k,d)
            o[yy[keep],xx[keep]]=c[variant,keep]
            out[idx]=zlib.compress(o.tobytes(),5)
    tmp=dest.with_suffix(".part");tmp.write_bytes(pickle.dumps((out,lost)));tmp.replace(dest)
    return out,lost
where={};miss={}
for a,gs in byid.items():
    for d,g in enumerate(gs[:16]):
        for k,f in enumerate(g['frames']):where.setdefault(f[0],[]).append((a,k,d,f))
jobs={}
for i,L in where.items():
    e=next((e for e in L if f'{e[0]}_{e[1]}' in z),None)
    if e is None:miss[i]=L[0][:3]
    else:jobs.setdefault(e[:2],[]).append((e[2],e[3]))
print(len(where),'frames in the bank, not made:',len(miss),list(miss.items())[:5],flush=True)
new_={};lost=[]
priority=(D/'last/keys').read_text().split()+['0_0','6_0','10_6','87_6','44_6']
rank=lambda job: priority.index('%s_%s'%job) if '%s_%s'%job in priority else len(priority)
jobs=dict(sorted(jobs.items(),key=lambda e:rank(e[0])))
if os.getenv('PREVIEW'):jobs={k:v for k,v in jobs.items() if rank(k)<len(priority)}
with get_context('fork').Pool(int(os.getenv('JOBS',3))) as pool:
    for j,(o,l) in enumerate(pool.imap_unordered(work,jobs.items())):
        new_|=o;lost+=l
        if j%25==0: print(j,len(new_),flush=True)
if os.getenv('PREVIEW'):sys.exit()
assert len(new_)==6*len(where)
DROP=set(map(int,os.getenv('DROP',(D/'drop.txt').read_text().strip()).split(',')))
excluded=set()
for i,L in where.items():
    if all(a in DROP for a,k,d,f in L):
        a,k,d,_=L[0]
        for bank in banks:excluded.add(bank[a][d]['frames'][k][0])
for i in excluded:del new_[i]
lost=[row for row in lost if row[2] not in DROP]
print('DROP',sorted(DROP),'original frames',len(excluded))
(D/'worstdir.txt').write_text(' '.join(f'{a}_{k}:{d}' for _,_,a,k,d in sorted(lost,key=lambda l:l[1])[:40]))
lost.sort(reverse=True);print('body pixels cut by the frame box, worst',lost[:6],'median',lost[len(lost)//2][0]);lost.sort(key=lambda l:l[1]);print('overlap with the original, worst',[(round(l[1],2),*l[2:]) for l in lost[:12]],'median',round(lost[len(lost)//2][1],2))
ov={}
for l in lost:ov.setdefault(l[2:4],[]).append(l[1])
(D/'overlap.txt').write_text(''.join(f'{a}_{k} mean {sum(v)/len(v):.2f} worst {min(v):.2f}\n' for (a,k),v in sorted(ov.items(),key=lambda e:sum(e[1])/len(e[1]))))
(D/'worst40.txt').write_text(' '.join(f'{a}_{k}:'+str(min((l[1],l[4]) for l in lost if l[2:4]==(a,k))[1]) for a,k in sorted(ov,key=lambda e:sum(ov[e])/len(ov[e]))[:40]))
M=D/'pack/Characters';M.mkdir(parents=True,exist_ok=True);by={};size=0
for i in new_:by.setdefault(i//128,[]).append(i)
for file in M.glob('*.rhc'):
    if int(file.stem) not in by:file.replace(D/'last'/file.name)
for g,I in by.items():
    real=(REAL/f'{g:05}.rhc').read_bytes();b=bytearray(b'RHCHAR01'+bytes(16*128))
    for i in I:
        src=struct.unpack_from('<4I',real,8+16*(i%128));assert src[3],i;c=new_[i];struct.pack_into('<4I',b,8+16*(i%128),src[0],99,len(b),len(c));b+=c
    tmp=M/f'{g:05}.part';tmp.write_bytes(b);tmp.replace(M/f'{g:05}.rhc');size+=len(b)
print(len(new_),'packed in',len(by),'files',min(by),max(by),size>>10,'KB')
