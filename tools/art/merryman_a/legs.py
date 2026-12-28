"""Movements whose original legs are the same pixels as pose 2_2's get 2_2's legs; prints the keys changed (aliased pictures too)."""
import sys,io,contextlib,json;from pathlib import Path
D=Path(__file__).resolve().parent;sys.path[:0]=['tools',str(D)]
import numpy as np
with contextlib.redirect_stdout(io.StringIO()):from look import byid,B
z=dict(np.load(D/'poses.before_legs.npz'));al=json.loads((D/'aliases.json').read_text());n=[str(x) for x in z['names']]
def low(k):
    a,f=map(int,k.split('_'));o=np.zeros((16,110,110,4),np.uint8)
    for d in range(16):
        w,h,px=B.decode(byid[a][d]['frames'][f][0]);x,y=byid[a][d]['frames'][f][2]-95,byid[a][d]['frames'][f][3]-65;s=np.frombuffer(px,np.uint8).reshape(h,w,4)
        for r in range(max(0,-y),min(h,110-y)):
            c=slice(max(0,-x),min(w,110-x));o[d,r+y,c.start+x:c.stop+x]=s[r,c]
    o[o[...,3]<200]=0;return o[:,76:].astype(int)
z["2_2"][[i for i,q in enumerate(n) if q in("knL","anL","toL","knR","anR","toR")],2]+=1.2
ref=low('2_2');m=ref[...,3]>0;L=[i for i,q in enumerate(n) if q in('knL','anL','toL','knR','anR','toR')];ch=[]
for k in sorted(set(al.values())):
    if k=='2_2':continue
    v=low(k);w=(v[...,3]>0);same=((abs(v-ref).sum(-1)<40)&m&w).sum()/max((m|w).sum(),1)
    if same>.55:ch.append((k,round(float(same),2)))
print(ch,file=sys.stderr)
for a in [a for a,b in al.items() if b=="2_2"]:z[a]=z["2_2"]
for k,_ in ch:
    p=z[k].copy();d=(z['2_2'][n.index('hiL')]+z['2_2'][n.index('hiR')]-p[n.index('hiL')]-p[n.index('hiR')])/2;p[L]=z['2_2'][L]
    for q in 'LR':p[n.index('hi'+q)]=z['2_2'][n.index('hi'+q)]
    for j in range(len(n)):
        if j not in L and n[j][:2]!='hi' and np.isfinite(p[j]).all() and n[j]!='face' and n[j][:3]!='bow':p[j]=p[j]+[0,0,0]
    for a in [a for a,b in al.items() if b==k]+[k]:z[a]=p
np.savez(D/'poses.npz',**z);print(*[k for k,_ in ch])
