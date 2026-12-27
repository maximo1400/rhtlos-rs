"""Apply stance constraints to a planted run stride and the alert walk."""
def contacts(J,seq,L,leg,U,np):
 for a in [10,143]:
  for k,key in enumerate(seq[a]):
   if seq[a].index(key)!=k:continue
   j=J[key]
   for s,q in [('R',1),('L',-1)]:
    if a==10:
     phase=(k//2+(8 if q==-1 else 0))%16
     if phase not in [4,5,6]:continue
     target=np.array([4.1*q,12.55-7*(phase-4),1.98]);v=np.array([1.17*q,6.98,0])
    else:
     phase=(k+(11 if q==1 else 0))%22
     if 4<phase<17:continue
     target=np.array([3.2*q,-2*(phase if phase<17 else phase-22)-.18,1.98]);v=np.array([2*q,6.75,0])
    delta=j['hi'+s]-target
    drop=max(0,delta[2]-np.sqrt((L[2]+L[3]-.04)**2-delta[:2]@delta[:2]))
    if drop>0:
     for n in j:
      if n not in ('face','swF'):j[n]=j[n]-[0,0,drop]
    assert leg(j,s,target,v)
