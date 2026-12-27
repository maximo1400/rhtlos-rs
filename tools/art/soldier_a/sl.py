"""Soldier A: look at the sprites. cell(f,pad) RGBA with the origin at (OX,OY)."""
import sys;sys.path.insert(0,'tools')
from rhsprites import *
import numpy as np
from PIL import Image,ImageDraw
W_=__import__('pathlib').Path(__file__).parent
B=SpriteBank();_g={}
def groups(v=0):
    if v not in _g:
        d={}
        for g in read_rhs(DATA_DIR/'Characters'/f'Soldier A0{v}.rhs')[0]['groups']: d.setdefault(g['flags'],[]).append(g)
        _g[v]=d
    return _g[v]
OX,OY,CW,CH=110,140,220,220     # the pack's origin (150,115)? see calib in org()
def cell(f,x0=0,y0=0,W=300,H=300):
    r=B.decode(f[0]);c=np.zeros((H,W,4),np.uint8)
    if r is None: return c
    w,h,px=r;a=np.frombuffer(px,np.uint8).reshape(h,w,4);X,Y=f[2]-x0,f[3]-y0
    ya,xa=max(Y,0),max(X,0);s=a[ya-Y:H-Y,xa-X:W-X];c[ya:ya+s.shape[0],xa:xa+s.shape[1]]=s;return c
def sheet(rows,out,box=(110,70,80,90),z=3,v=0,bg=(120,130,100)):
    """rows: list of lists of (variant,anim,dir,frame)"""
    x0,y0,w,h=box;C=max(map(len,rows));im=Image.new('RGBA',(C*w,len(rows)*h),bg+(255,))
    for j,r in enumerate(rows):
        for i,(v,a,d,k) in enumerate(r): im.alpha_composite(Image.fromarray(cell(groups(v)[a][d]['frames'][k],x0,y0,w,h)),(i*w,j*h))
    im=im.convert('RGB').resize((C*w*z,len(rows)*h*z),0);im.save(out);print(im.size)
