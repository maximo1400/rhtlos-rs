"""sheet.py OUT ANIM:FRAME,.. DIRS ZOOM [H]: originals enlarged, poses down, directions across."""
import sys;from look import *;from PIL import ImageDraw
J=sys.argv[2].split(',');D=list(map(int,sys.argv[3].split(',')));Z=int(sys.argv[4]);W,H=64,68
s=Image.new('RGBA',(len(D)*W,len(J)*H),(120,132,108,255))
for i,j in enumerate(J):
    a,k=map(int,j.split(':'))
    for n,d in enumerate(D): s.alpha_composite(Image.fromarray(cell(byid[a][d]['frames'][k],118,92,W,H)[0]),(n*W,i*H))
s=s.convert('RGB').resize((s.width*Z,s.height*Z),0);d=ImageDraw.Draw(s)
for i,j in enumerate(J): d.text((3,i*H*Z+3),j,fill='white')
s.save(sys.argv[1]);print(s.size)
