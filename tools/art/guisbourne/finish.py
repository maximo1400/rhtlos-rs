import numpy as np
from pathlib import Path
D=Path(__file__).parent;z=np.load(D/'fit.npz');L=np.load(D/'shape.npz')['lengths'].astype(float)
U=lambda a:a/np.linalg.norm(a);out={};N=list(z['names'])
for a,n in [(3,4),(6,22)]:
 data=np.stack([z[f'{a}_{k}'] for k in range(n)]).astype(float)
 for k,P in enumerate(data):
  j=dict(zip(N,P.copy()));targets={};lower=0
  for s,sign in [('L',-1),('R',1)]:
   phase=(k+(11 if s=='R' else 0))%22
   A=j['an'+s].copy();V=j['to'+s]-A
   if a==3:A=np.array([sign*4.45,-2.25,1.98]);V=np.array([sign*2.96,6.4,0])
   elif phase<=4 or phase>=17:
    A=np.array([sign*3.18,-2.*(phase if phase<17 else phase-22)-.18,1.98]);V=np.array([sign*2,6.75,0])
   else:
    A[2]=max(A[2],2.05);V[2]=max(V[2],(1.97-A[2])*.90)
    if 8<=phase<=14:
     lift=.95*np.sin(np.pi*(phase-7)/8);A[2]+=lift;V[2]+=.18*lift
    if phase in (14,15,16):A[0]=sign*[3.9,4.05,3.72][phase-14]
    if phase in (5,6,7):
     V=U(V)*L[4];A[1]=6.6-2*phase-V[1];A[0]=sign*5.18-V[0]
   targets[s]=(A,A+U(V)*L[4]);delta=j['hi'+s]-A
   lower=max(lower,delta[2]-np.sqrt((L[2]+L[3]-.045)**2-delta[:2]@delta[:2]))
  P[:,2]-=lower;j=dict(zip(N,P))
  for s,(A,O) in targets.items():
   H=j['hi'+s];d=np.linalg.norm(A-H);u=(A-H)/d;along=(L[2]**2-L[3]**2+d*d)/(2*d)
   pole=np.array([-.15 if s=='L' else .15,1.,0]);v=U(pole-u*(pole@u))
   j['kn'+s][:]=H+along*u+np.sqrt(max(0,L[2]**2-along**2))*v
   j['an'+s][:]=A;j['to'+s][:]=O
  if a==3:
   for s,sign in [("L",-1),("R",1)]:
    a0,e,w,f=[j[n+s] for n in ("sh","el","wr","ha")];v=f-w;e[:]=a0+U(e-a0+[sign*1.65,0,0])*L[5];w[:]=e+U(w-e)*L[6];f[:]=w+v
  out[f'{a}_{k}']=P
out.update({'3_4':out['3_2'],'3_5':out['3_1']})
np.savez(D/'poses.npz',names=N,cam=z['cam'],**out)
