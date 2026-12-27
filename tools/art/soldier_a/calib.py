"""calib.py measure|step : colours from the sprites. measures.npz: per variant and material the 12/50/88 percentiles of inner pixels in 3:0 and others; step: compares tmp/ANIM_FRAME.png (variant 0) and corrects colours.json."""
import sys,json;sys.path.insert(0,'/home/max/.cache/robinhood-rs/remake/soldier_a')
import numpy as np,raster;from PIL import Image
from scipy.ndimage import minimum_filter,maximum_filter
from model import build,joints
R='/home/max/.cache/robinhood-rs/remake/soldier_a/';KEY=[(int(a),int(k)) for a,k,i in np.load(R+'all/key.npy')];im,al=np.load(R+'all/im.npy',mmap_mode='r'),np.load(R+'all/al.npy');EM=np.array(Image.open(R+'emblem.png'))
MAT=['mail','hood','plate','helm','shoe','tab','stripe','hem','shield','lion','shedge','shback','belt','garter','skin','hand','scab','blade','guard','grip','brass','strap','sole','eye','lip'];Mi={m:i for i,m in enumerate(MAT)}
def labels(z,job):
    m=build(joints(z,job));s=raster.samples(m);mi=np.array([Mi[x] for x in m.m]);o=[]
    for d in range(16):
        f,uv=raster.view(m,d,3,s);l=np.where(f<0,-1,mi[f]);q=l==Mi['shield'];e=EM[((15-uv[...,1])*32).clip(0,1023).astype(int),((uv[...,0]+11)*32).clip(0,703).astype(int)];l[q&(e[...,0]>127)]=Mi['lion'];l[q&(e[...,1]>127)]=Mi['shedge']
        b=l.reshape(150,3,160,3).transpose(0,2,1,3).reshape(150,160,9);o.append(np.where((b==b[...,:1]).all(-1),b[...,0],-1))
    return np.array(o)
P=(12,50,88)
def stat(px,lab): return {m:([np.percentile(px[lab==i],p,axis=0).tolist() for p in P],int((lab==i).sum())) for m,i in Mi.items() if (lab==i).sum()>=12}
if __name__=='__main__':
    z=np.load(sys.argv[2]);jobs=sys.argv[3].split(',');L=np.array([labels(z,j) for j in jobs]);n=[KEY.index(tuple(map(int,j.split('_')))) for j in jobs];L=np.where(al[n]>200,L,-1)
    if sys.argv[1]=='measure':
        o={v:stat(im[n][...,3*v:3*v+3],L) for v in range(6)};json.dump(o,open(R+'measures.json','w'))
        for m in MAT:
            if m in o[0]: print(m,o[0][m][1],[np.round(o[v][m][0]).astype(int).tolist() for v in range(6)])
    else:
        U=110;R_=[]
        for j in jobs:
            b=np.array(Image.open(R+f'tmp/{j}.png').convert('RGBA').resize((440,440),Image.BOX)).astype(float)
            for d in range(16):
                X,Y=d%4*U,d//4*U;q=np.zeros((150,160,4));q[20:130,25:135]=b[Y:Y+110,X:X+110];R_.append(q)
        R_=np.array(R_).reshape(len(jobs),16,150,160,4);L=np.where(R_[...,3]>250,L,-1);a=stat(R_[...,:3],L);o=json.load(open(R+'measures.json'))['0'];C=json.load(open(R+'colours.json'))
        for m in a:
            if m in o and m in C and m not in('eye','lip','belt','garter','hand','stripe','shield','lion','shback'):
                r=((np.array(o[m][0])+4)/(np.array(a[m][0])+4))**2.2;w=min(1,a[m][1]/60)*.8
                r=np.clip(r,.35,2.6);med=r[1:2];l=r.mean(1,keepdims=True);r=med*np.clip(l/l[1:2],.5,2);nw=np.clip(((np.array(C[m])/255+.01)**2.2*r**w),0,1)**(1/2.2)*255;print(m,a[m][1],'orig',np.round(o[m][0][1]),'now',np.round(a[m][0][1]),'->',np.round(nw[1]));C[m]=nw.round(1).tolist()
        json.dump(C,open(R+'colours.json','w'))
