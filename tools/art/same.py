"""same.py LOOKFOLDER RHS_A RHS_B...: do figures share their poses? overlap of the outlines of A with each B, movement by movement (1 = same pose)"""
import sys,io,contextlib;from pathlib import Path
sys.path[:0]=['tools'];import numpy as np
from rhsprites import *
B=SpriteBank()
def load(n):
    d={}
    for g in read_rhs(DATA_DIR/'Characters'/(n+'.rhs'))[0]['groups']:d.setdefault(g['flags'],[]).append(g)
    return d
def sil(f):
    r=B.decode(f[0]);o=np.zeros((170,200),bool)
    if r is None:return o
    w,h,px=r;a=np.frombuffer(px,np.uint8).reshape(h,w,4)[...,3]>200;X,Y=f[2]-50,f[3]-35
    y0,y1,x0,x1=max(0,-Y),min(h,170-Y),max(0,-X),min(w,200-X)
    if y1>y0 and x1>x0:o[y0+Y:y1+Y,x0+X:x1+X]=a[y0:y1,x0:x1]
    return o
A=load(sys.argv[1])
for n in sys.argv[2:]:
    C=load(n);r={}
    for k in A:
        if k in C:
            v=[]
            for d in (0,5,10):
                if d<min(len(A[k]),len(C[k])):
                    p,q=A[k][d]['frames'],C[k][d]['frames'];v.append(len(p)==len(q) and np.mean([(sil(i)&sil(j)).sum()/max(1,(sil(i)|sil(j)).sum()) for i,j in zip(p,q)][::2]))
            r[k]=round(float(np.mean(v)),2)
    print(sys.argv[1],n,'movements',len(A),len(C),'shared',len(r),'median',np.median(list(r.values())),'below .8:',{k:v for k,v in r.items() if v<.8})
