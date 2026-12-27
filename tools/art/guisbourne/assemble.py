from index import *
base=np.load(D/'base.npz');N=list(base['names'])+['swF','swT','face'];L=np.load(D/'shape.npz')['lengths'].astype(float)
norm=np.linalg.norm
def U(v):return v/max(norm(v),1e-7)
def face(j):
 z=U(j['chest']-j['pelvis']);x=U(j['shR']-j['shL']);y=U(np.cross(z,x))
 return U(y-.17*z) if z[2]<.73 else U(.42*y+[0,.58,-.18])
def leg(j,s,A,V):
 H=j['hi'+s];K=j['kn'+s];u=U(A-H);d=norm(A-H)
 if d>L[2]+L[3]-.005 or d<2:return False
 along=(L[2]**2-L[3]**2+d*d)/(2*d);pole=K-H
 v=U(pole-u*(pole@u));j['kn'+s]=H+along*u+np.sqrt(max(0,L[2]**2-along**2))*v
 j['an'+s]=A;j['to'+s]=A+L[4]*U(V);return True
J={}
for key in ids.values():
 if key in base:
  j=dict(zip(base['names'],base[key]));j.update(swF=np.zeros(3),swT=j['haR']+[0,26,0])
 else:
  path=D/'raw'/f'{key}.npz'
  if not path.exists():continue
  j={k:v.astype(float) for k,v in np.load(path).items()}
 j['face']=face(j);J[key]=j
for key,j in J.items():
 a,k=map(int,key.split('_'))
 if a in [3,6]:continue
 if a in (202,203,204,205):j['face']=U(j['face']+np.array([(.65 if k==1 else 1.55)*(1 if a%2==0 else -1),0,0]))
 z=U(j['chest']-j['pelvis']);x=U(j['hiR']-j['hiL']);y=U(np.cross(z,x))
 j['scA']=j['pelvis']-6*x+2*z
 j['scB']=j['scA']+26*U(-4*x-9*y-24*z)
 if a!=36 and j['scB'][2]<.9:
  h=.9-j['scA'][2];j['scB']=j['scA']+U((j['scB']-j['scA'])*[1,1,0])*np.sqrt(max(0,676-h*h))+[0,0,h]
 if a in [35,36,118,120,127] or z[2]<.45:continue
 for s in 'LR':
  A=j['an'+s].copy();V=j['to'+s]-A
  ref=J['3_0'] if a in [1,141,142,140,164,165,166,202,203,204,205,206,207,209] else J.get('52_7') if 52<=a<=103 else None
  if ref is not None and norm(A-ref['an'+s])<3.4:
   A=ref['an'+s].copy();V=ref['to'+s]-A
  if A[2]<2.85 and abs(V[2])<2.1:
   A[2]=1.98;V[2]=0;leg(j,s,A,V)
from contact import contacts
contacts(J,seq,L,leg,U,np)
out={key:np.stack([J[q][n] for n in N]) for key,q in jobs.items() if q in J}
for key,P in out.items():
 assert np.isfinite(P).all(),key
 for s in 'LR':
  for chain,ll in [('hi kn an to',[2,3,4]),('sh el wr ha',[5,6,7])]:
   v=[P[N.index(n+s)] for n in chain.split()]
   assert np.max(abs(norm(np.diff(v,axis=0),axis=1)-L[ll]))<.001,key
np.savez(D/'poses.npz',names=N,cam=base['cam'],**out)
print(len(J),'unique',len(out),'frames',flush=True)
