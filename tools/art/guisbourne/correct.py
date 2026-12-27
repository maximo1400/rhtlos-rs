from more import *
import more as M,shutil
folder=D/'pre_correction';folder.mkdir(exist_ok=True)
z=np.load(D/'poses.npz')
def pose(k):return np.stack([z[k][list(z['names']).index(n)] for n in names])
def vec(a):return np.asarray(a,float)
def body(h,c,head,ank,arms):
 p=pose('3_0');p[0]=h;p[1]=c;p[2]=(vec(head)+c)/2;p[3]=head
 for i,s in enumerate([-1,1]):
  b=4+i*8;p[b]=vec(c)+[s*7.5,0,0];p[b+1:b+4]=arms[i]
  p[b+4]=vec(h)+[3*s,0,0];p[b+5:b+7]=ank[i];p[b+7]=p[b+6]+[s,6,0]
 return p
starts={};swords={}
for k in range(3):
 p=pose('36_3');p[:,1]-=[9,8,4][k];p[:,2]-=[18,13,7][k];starts[f'36_{k}']=p
for k in range(1,7):
 h,c,hd=[([0,0,5],[0,-14,13],[0,-16,20]),([0,0,5],[0,-8,19],[0,-6,25]),([0,0,5],[0,-6,20],[0,-1,25]),([0,0,8],[0,4,23],[0,10,26]),([0,0,17],[0,7,32],[0,12,37]),([0,0,23],[0,6,38],[0,10,43])][k-1]
 legs=[[[s*5,13,9],[s*6,24,3]] for s in (-1,1)]
 if k>=2:legs=[[[s*5,12,14],[s*6,21-3*(k-2),2]] for s in (-1,1)]
 if k>=4:legs[0]=[[-5,3,12],[-5,-5,2]]
 hand,tip=[([10,0,5],[1,1,29]),([14,-7,2],[8,18,3]),([14,-5,2],[8,20,4]),([14,1,4],[13,26,2]),([11,8,11],[9,33,15]),([9,15,19],[-5,34,32])][k-1]
 p=body(h,c,hd,legs,[[[-11,2,c[2]+1],[-12,9,hd[2]],[-11,13,hd[2]]],[[11,c[1]-4,c[2]-8],vec(hand)+[0,-2,2],hand]])
 if k<=4:starts[f'49_{k}']=p.copy()
 key=f'110_{k}';starts[key]=p;swords[key]=[hand,tip]
for key,src,grip,tip in [
 ('104_5','104_4',[12,4,24],[8,20,4]),('104_6','104_4',[13,10,21],[8,35,21]),('104_7','52_7',[11,19,25],[-9,37,36]),
 ('107_6','109_0',[9,-4,6],[-6,-26,12]),('156_4','156_3',[17,2,43],[13,28,44]),('156_6','156_7',[13,8,32],[10,34,37]),('76_2','76_1',[10,15,45],[-16,17,50]),('75_7','52_7',[4,20,28],[2,46,30])]:
 p=pose(src);p[15]=grip;p[14]=vec(grip)+[0,-2,-1];p[13]=(p[12]+p[14])/2+[4,-3,1];starts[key]=p;swords[key]=[grip,tip]
M.bl=swords;M.armed=lambda k:k in swords;M.seed=lambda k:(starts[k],k)
for k in starts:
 path=D/'raw'/(k+'.npz')
 if not (folder/path.name).exists():shutil.copy2(path,folder/path.name)
for group in [['36_0','36_1','36_2'],[k for k in starts if k.startswith('49_')],list(swords)]:
 M.run(group)
