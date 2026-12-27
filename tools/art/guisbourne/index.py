from look import *
from pathlib import Path
D=Path(__file__).parent
ids={};jobs={};seq={}
for a in [3,6,10,52,54,*byid]:
 seq[a]=[]
 for k,f in enumerate(byid[a][8]['frames']):
  key=f'{a}_{k}';bank=tuple(byid[a][d]['frames'][k][0] for d in range(16));ids.setdefault(bank,key);jobs[key]=ids[bank];seq[a].append(ids[bank])
if __name__=='__main__':
 from PIL import ImageDraw
 print(len(ids),len(jobs))
 im=Image.new('RGB',(1200,90*((len(ids)+14)//15)),(119,130,104));dr=ImageDraw.Draw(im)
 for i,j in enumerate(ids.values()):
  a,k=map(int,j.split('_'));x=i%15*80;y=i//15*90
  p=Image.fromarray(cell(byid[a][4 if i%2 else 8]['frames'][k],110,86,80,90)[0]);im.paste(p,(x,y),p);dr.text((x,y),j)
 im.save(D/'inventory.png')
 for a in (10,52,54,59,104,107,143,169,219):print(a,seq[a])
