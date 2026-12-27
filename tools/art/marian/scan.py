from look import *
from pathlib import Path
D=Path(__file__).parent
print([v[0] for v in byid[3][8]['frames']])
sheet=Image.new('RGBA',(4*48,4*64),(119,132,108,255))
V=[]
for d in range(16):
 a=cell(byid[3][d]['frames'][0])[0];V.append(a)
 y,x=np.where(a[...,3]==255);print(d,x.min(),x.max(),y.min(),y.max(),len(y))
 sheet.alpha_composite(Image.fromarray(a).crop((31,33,79,97)),(d%4*48,d//4*64))
sheet.convert('RGB').resize((1152,1536),0).save(D/'standing.png')
V=np.array(V)
for y in range(30,90,3):
 a=V[:,y:y+3];p=a[a[...,3]==255,:3]
 if len(p):print(y,np.percentile(p,[25,50,85],axis=0).astype(int).tolist())
