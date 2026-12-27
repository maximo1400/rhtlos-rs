"""cmp.py BAKEDIR OUT ANIM:FRAME,.. [DIRS] [ZOOM] [fine]: original above, figure at the same grain below; fine: also at double grain. PAD as baked."""
import sys,os;from look import *;from PIL import ImageDraw
J=sys.argv[3].split(',');D=list(map(int,sys.argv[4].split(','))) if len(sys.argv)>4 else [8,4,0,12];Z=int(sys.argv[5]) if len(sys.argv)>5 else 3;fine='fine' in sys.argv
PAD=int(os.environ.get('PAD','40'));U=110+2*PAD;W=int(os.environ.get('W','60'));H=int(os.environ.get('H','64'));DX=int(os.environ.get('DX','0'));n_=3 if fine else 2
im=Image.new('RGBA',(len(D)*W*Z,len(J)*n_*H*Z),(120,132,108,255));dr=ImageDraw.Draw(im);up=lambda i,z:i.resize((i.width*z,i.height*z),0)
for r,j in enumerate(J):
    a,k=map(int,j.split(':'));b=Image.open(f'{sys.argv[1]}/{a}_{k}.png').convert('RGBa');g=[b.resize((U*4*q,U*4*q),Image.BOX).convert('RGBA') for q in (1,2)]
    for c,d in enumerate(D):
        x0,y0=150-W//2+DX,155-H+2;o=cell(byid[a][d]['frames'][k],x0,y0,W,H)[0].copy();o[...,3]=np.where(o[...,3]==255,255,0);X,Y=c*W*Z,r*n_*H*Z
        im.alpha_composite(up(Image.fromarray(o),Z),(X,Y));bx=(d%4*U+x0-95+PAD,d//4*U+y0-65+PAD);bx=(*bx,bx[0]+W,bx[1]+H)
        im.alpha_composite(up(g[0].crop(bx),Z),(X,Y+H*Z))
        if fine: im.alpha_composite(up(g[1].crop([2*v for v in bx]),Z//2),(X,Y+2*H*Z))
    dr.text((3,r*n_*H*Z+2),j,fill='white')
im.convert('RGB').save(sys.argv[2]);print(im.size)
