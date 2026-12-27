"""emblem.py : emblem.png from outlines drawn over the picture read back from the sprites (v_shield.png, shield.npz). Red: the lion; green: the rim.
Places in 1/32.36 units, from u=-11, v=15 (the pixels of v_emblem.png's left half)."""
import sys;sys.path.insert(0,'/home/max/.cache/robinhood-rs/remake/soldier_a')
import numpy as np;from PIL import Image,ImageDraw
from model import heater,TOP,arch
P='/home/max/.cache/robinhood-rs/remake/soldier_a/'
BODY=[(286,262),(300,238),(322,246),(345,232),(366,242),(392,232),(408,246),(428,248),(424,280),(438,300),(424,322),(436,350),(424,376),(440,410),(432,446),   # head and mane, down the back
 (462,452),(490,470),(516,500),(534,540),(530,590),(506,632),(470,652),(462,690),(436,716),(404,744),(372,772),(336,778),(302,760),(318,748),(300,738),(330,726),(366,716),(384,694),  # tail root, haunch, lower foot
 (352,686),(300,690),(262,684),(236,690),(204,672),(222,662),(200,646),(230,640),(262,648),(306,646),(346,632),(362,606),(356,576),(326,546),(300,510),(284,474),(262,452),  # other leg, belly
 (232,460),(202,474),(168,470),(142,446),(162,440),(146,424),(182,420),(214,410),(238,392),(232,362),(212,322),(190,286),(160,256),(130,236),(152,230),(140,206),(170,212),(180,198),(202,214),(222,242),(240,284),(258,322),(284,340),(306,336),(312,312),(292,300),(306,286)]  # fore paws, breast, jaw
HOLE=[(440,492),(468,488),(494,508),(506,548),(496,592),(472,614),(444,596),(430,560),(428,520)]
TAIL=[(466,460),(470,420),(462,384),(466,346),(478,318),(462,290),(450,262),(470,250),(484,228),(504,246),(530,256),(528,290),(510,314),(494,330),(490,356),(486,388),(494,424),(506,470),(496,486)]
SHIFT=(4,13)
def rim_poly(d,c):
    """the shield's outline drawn in by d"""
    vs=np.concatenate([np.linspace(-15.3,TOP,200)]);r=np.array([(heater(v),v) for v in vs]);t=np.gradient(r,axis=0);t/=np.linalg.norm(t,axis=1)[:,None];q=r-np.stack([t[:,1],-t[:,0]],1)*d
    from numpy import interp
    q=q[(q[:,0]>0)&(q[:,1]<TOP-d)];x=interp(TOP-d,q[:,1],q[:,0]);top=[(u,arch(u)-d) for u in np.linspace(x,-x,20)]
    return [tuple(p) for p in q]+top+[(-a,b) for a,b in q[::-1]]
S=64;to=lambda p:((p[0]+11)*S,(15-p[1])*S);im=Image.new('RGB',(22*S,32*S));D=ImageDraw.Draw(im)
D.rectangle([0,0,22*S,32*S],fill=(0,255,0));D.polygon([to(p) for p in rim_poly(1.7,0)],fill=(0,0,0))
q=lambda L:[((x+SHIFT[0])/32.36*S,(y+SHIFT[1])/32.25*S) for x,y in L]
D.polygon(q(BODY),fill=(255,0,0));D.polygon(q(HOLE),fill=(0,0,0));D.polygon(q(TAIL),fill=(255,0,0));B_=np.array(im);from_=B_[...,0]>127;from scipy.ndimage import distance_transform_edt as edt;B_[...,2]=np.where(from_&(edt(from_)<.75*S),255,0);im=Image.fromarray(B_).resize((22*32,32*32),Image.LANCZOS);im.save(P+'emblem.png')
o=np.array(im);z=np.load(P+'shield.npz')['T'];t3=np.array(Image.fromarray(z[...,9:12].clip(0,255).astype('uint8')).resize((704,1024),Image.BICUBIC));ov=np.where(o[...,:1]>127,(t3*.4+np.array([20,20,150])).astype('uint8'),t3)
f=np.where(o[...,:1]>127,(225,16,16),np.where(o[...,1:2]>127,(130,126,108),(236,226,204))).astype('uint8');Image.fromarray(np.concatenate([t3,ov,f],1)).save(P+'v_emblem.png')
