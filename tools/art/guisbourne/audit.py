from index import *
from PIL import ImageDraw
z=np.load(D/'poses.npz');N=list(z['names']);report=[]
for a in [3,6,10,143,35]:
 P=np.array([z[k] for k in seq[a]])
 print(a,'seam and largest joint motion',np.linalg.norm(P[0]-P[-1],axis=1).max().round(2),np.linalg.norm(np.diff(P,axis=0),axis=2).max().round(2))
 if a in [10,143]:print('ankles',P[:,N.index('anL'),:].round(1).T)
for key,parent in jobs.items():
 assert np.array_equal(z[key],z[parent]),key
 assert (D/f'out2/{key}.png').samefile(D/f'out2/{parent}.png'),key
for i,key in enumerate(ids.values()):
 a,k=map(int,key.split('_'));atlas=Image.open(D/f'out2/{key}.png')
 U=atlas.width//16;M=np.array(atlas.getchannel('A').resize((4*U,4*U),Image.Resampling.BOX))>127
 scores=[]
 for d in range(16):
  x=d%4*U;y=d//4*U;v=M[y:y+U,x:x+U];p=(U-110)//2
  if v[0].any() or v[-1].any() or v[:,0].any() or v[:,-1].any():print('edge',key,d)
  src=cell(byid[a][d]['frames'][k],95-p,65-p,U,U)[0][...,3]==255
  scores.append((src&v).sum()/(src|v).sum())
 report.append((np.mean(scores),key,np.argmin(scores)))
for x in sorted(report):print('%.3f %s %d'%x)
print('mean',np.mean([r[0] for r in report]))
