"""six.py calibrate | six.py [KEY...] : people/paint.py for the six colourings, the tones worked out once: cN/out3. env JOBS, SKIP"""
import sys,os;from pathlib import Path;S=Path(__file__).resolve().parent;_a=sys.argv[1:];sys.argv=['paint.py',str(S/'c0')]
sys.path.insert(0,str(S.parent/'people'))
from paint import *
import importlib.util as IU
def col(v): s=IU.spec_from_file_location(f'col{v}',S/f'c{v}/colors.py');m=IU.module_from_spec(s);s.loader.exec_module(m);return m.C
SHB=float(os.getenv('SHB','.01'))   # the calmed shield a little lighter, as measured
def six(key):
    outs=[S/f'c{v}/out3/{key}.png' for v in range(6)]
    if os.getenv('SKIP') and all(p.exists() for p in outs): return
    t0=time.time();L,names,W=tones(key,room(key));sh=np.zeros((6,4*W,4*W,4),np.uint8)
    for d,(I,T,y0,x0) in enumerate(L):
        Y,X=d//4*W+y0,d%4*W+x0;c=np.zeros((6,*I.shape,4),np.uint8)
        sh_=np.isin(T,[names.index(n) for n in('shield','lion','lione') if n in names])   # the painted front calmer than paint.py makes prints
        if sh_.any(): f=sh_.astype(float);I=np.where(sh_,SHB+.5+1.35*(.3*I+.7*blur(I*f,6)/np.maximum(blur(f,6),1e-3)-.5),I)
        for i,n in enumerate(names):
            e=T==i
            if not e.any(): continue
            for v in range(6):
                lut,C_=LU[v];k,q=(lut[n+'_k'],lut[n+'_c']) if n+'_k' in lut else (np.linspace(0,1,33),C_[n]);x=np.interp(I[e],k,np.arange(33));w=x.astype(int).clip(0,31);f=(x-w)[:,None]
                c[v][e]=np.c_[(q[w]*(1-f)+q[w+1]*f).clip(0,255),np.full(len(x),255)]
        sh[:,Y:Y+I.shape[0],X:X+I.shape[1]]=c
    for v,p in enumerate(outs): q=p.with_suffix('.tmp.png');Image.fromarray(sh[v]).save(q,compress_level=1);q.replace(p)
    print(key,round(time.time()-t0,1),flush=True)
if __name__=='__main__':
    rp=lambda C_:{n:(lambda q,x:q[0]+np.minimum(2*x,1)*(q[1]-q[0])+np.maximum(2*x-1,0)*(q[2]-q[1]))(np.array(C_[n],float),np.linspace(0,1,33)[:,None]) for n in C_}
    LU=[]
    for v in range(6):   # thin or printed parts take the hand-set tones: their pixels in the original are mixed with the neighbours'
        lut=dict(np.load(S/f'c{v}/tones.npz'));C_=col(v)
        for n in ('lion','lione','scab','shback','belt','garter','skin','hand')+(('stripe',) if v<4 else ())+(('shield','stripe','tab') if v==4 else ()): lut.pop(n+'_k',None)
        lut['hood_c']=lut['helm_c']   # the hood's bright end had the coat's colour in it
        LU.append((lut,rp(C_)))
    with get_context('fork').Pool(int(os.getenv('JOBS',2))) as P: P.map(six,_a or list(dict.fromkeys(__import__('index').ids.values())),1)
