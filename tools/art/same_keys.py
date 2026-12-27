"""same_keys.py RHS_A RHS_B LEAST KEY...: the keys whose outline overlap between A and B is below LEAST (over 8 directions)"""
import sys;keys=sys.argv[4:];first,other,least=sys.argv[1],sys.argv[2],float(sys.argv[3]);sys.argv=[sys.argv[0],first]
import same as S,numpy as np
a_,b_=S.load(first),S.load(other);out=[]
for k in keys:
    a,t=map(int,k.split('_'));v=[]
    if len(a_[a][0]['frames'])!=len(b_[a][0]['frames']) or len(a_[a])!=len(b_[a]):out.append(k);continue
    for d in range(0,min(16,len(a_[a])),2):
        i,j=(S.sil(q[a][d]['frames'][t]) for q in (a_,b_));v.append((i&j).sum()/max(1,(i|j).sum()))
    if np.mean(v)<least:out.append(k)
print(*out)
