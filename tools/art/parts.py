"""parts.py FOLDER KEY...: in horizontal bands from head to foot, mean colour original | painted, outline overlap and the best small shift"""
import sys;A=sys.argv[2:];sys.argv=sys.argv[:2]
from judge import *
O=[];N=[]
for key in A:
    a,k=map(int,key.split('_'));im=Image.open(D/'out3'/f'{key}.png');U=im.width//4;p=(U//4-110)//2
    for d in range(16):
        t=np.asarray(im.crop((d%4*U,d//4*U,(d%4+1)*U,(d//4+1)*U))).astype(float).reshape(U//4,4,U//4,4,4);al=t[...,3:]/255;S=al.mean((1,3));c=(t[...,:3]*al).mean((1,3))/np.maximum(S,1e-3)
        O.append(org(byid[a][d]['frames'][k]));N.append(np.dstack([c,S>=.45])[p:p+110,p:p+110])
for y in range(35,100,5):
    q=[np.concatenate([i[y:y+5][i[y:y+5,:,3]>0][:,:3] for i in L]) for L in(O,N)]
    if min(map(len,q))>30:print(y,*[f'{len(x):6d} {x.mean(0).astype(int)} sd {x.mean(1).std():.0f}' for x in q],sep='  |  ')
sh={(y,x):np.mean([dist(o,np.roll(n,(y,x),(0,1))) for o,n in zip(O,N)]) for y in range(-2,3) for x in range(-1,2)}
print({k:round(v,3) for k,v in sorted(sh.items(),key=lambda t:t[1])[:4]},'now',round(sh[0,0],3))
