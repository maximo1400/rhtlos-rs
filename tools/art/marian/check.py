"""check.py BAKEDIR ANIM:FRAME,.. : overlap of the outlines, and the colours of cloak and gown by height, original | figure (25, 50, 85 percentiles)."""
import sys,os;from look import *
PAD=int(os.environ.get('PAD','40'));U=110+2*PAD;P={};sc=[]
for j in sys.argv[2].split(','):
    a,k=map(int,j.split(':'));g=np.array(Image.open(f'{sys.argv[1]}/{a}_{k}.png').convert('RGBa').resize((U*4,U*4),Image.BOX).convert('RGBA'));I=[]
    for d in range(16):
        o=cell(byid[a][d]['frames'][k],95-PAD,65-PAD,U,U)[0];n=g[d//4*U:(d//4+1)*U,d%4*U:(d%4+1)*U];A,B_=o[...,3]==255,n[...,3]>127;f=byid[a][d]['frames'][k];w,h,_=B.decode(f[0]);x0,y0=f[2]-95+PAD,f[3]-65+PAD
        W=np.zeros_like(B_);W[max(y0,0):y0+h,max(x0,0):x0+w]=1;I.append((A&B_).sum()/(A|(B_&W)).sum());y1=np.nonzero(A)[0].max();y0=np.nonzero(A)[0].min()
        for s,(p,m) in enumerate(((o,A),(n,B_&W))):
            c=p[...,:3].astype(int);yy=(np.mgrid[:U,:U][0]-y0)/(y1-y0+1e-9);r,gg,b=c[...,0],c[...,1],c[...,2];red=(r>1.5*gg)&(r>1.25*b);lt=c.min(-1)>62;lil=lt&(b>gg+10)&(b>=r-2);side='left' if d in(9,10,11,12,13,14,15) else 'right' if d in range(1,8) else 'mid'
            for nm,q in (('cloak '+('hood' if z==0 else 'mid' if z==1 else 'hem'),red&(yy>=lo)&(yy<hi)) for z,(lo,hi) in enumerate(((0,.16),(.2,.75),(.85,1.01)))): P.setdefault((nm,side),([],[]))[s].append(c[m&q])
            P.setdefault(('dark<30',side),([],[]))[s].append(np.repeat([[int(1000*(m&(c.max(-1)<30)).sum()/m.sum())]*3],2,0))
            for nm,q in (('white',lt&~lil),('lilac',lil)): P.setdefault((nm,side),([],[]))[s].append(c[m&q]);P.setdefault((nm+' n',side),([],[]))[s].append(np.repeat([[int(1000*(m&q).sum()/m.sum())]*3],2,0))
    sc.append(np.mean(I));print(j,'overlap',np.round(I,2).tolist(),round(np.mean(I),3))
for q in sorted(P): print(*q,*[('-' if not sum(map(len,v)) else np.percentile(np.concatenate(v),[25,50,85],axis=0).astype(int).tolist()) for v in P[q]],sep=' | ')
