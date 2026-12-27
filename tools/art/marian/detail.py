from look import *
from pathlib import Path
D=Path(__file__).parent
s=Image.new('RGBA',(6*52,4*58),(125,136,115,255))
for i,(a,k) in enumerate([(3,0),(3,3),(6,0),(6,6)]):
 for j,d in enumerate([8,6,4,0,12,10]):
  c=cell(byid[a][d]['frames'][k])[0]
  s.alpha_composite(Image.fromarray(c).crop((29,38,81,96)),(52*j,58*i))
s.convert('RGB').resize((1560,1160),0).save(D/'detail.png')
