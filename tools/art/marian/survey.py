import sys;from look import *;from PIL import ImageDraw
seen=set(f[0] for a in [*range(13),134] for f in byid[a][8]['frames']);L=[]
for a in sorted(byid):
    n=[]
    for k,f in enumerate(byid[a][8]['frames']):
        if f[0] not in seen: seen.add(f[0]);n.append(k)
    if n: L.append((a,n))
print(sum(len(n) for a,n in L),L)
W=92;im=Image.new('RGBA',(14*W*2,-(-len(L)*2//14)*84*2),(120,132,108,255));d=ImageDraw.Draw(im);c=0
for a,n in L:
    k=n[len(n)//2]
    for q in (6,12):
        o=Image.fromarray(cell(byid[a][q]['frames'][k],150-W//2,82,W,84)[0]).resize((W*2,168),0);im.alpha_composite(o,(c%14*W*2,c//14*168));d.text((c%14*W*2+2,c//14*168),f'{a}:{k}',fill='white');c+=1
im.convert('RGB').save(sys.argv[1]);print(im.size)
