import sys;sys.path[:0]=['tools',str(__import__('pathlib').Path(__file__).parent)]
from look import *
from model import figure,joints
from PIL import ImageDraw
from math import *
D=__import__('pathlib').Path(__file__).parent;z=dict(np.load(D/'poses.npz'));names=list(z['names']);cam=z['cam'];s35=sin(radians(35))
def verts(a,k):
    m=figure(joints(z,f'{a}_{k}'));return np.array(m.v),m.f
def shade(v,f,d,lx,ly,Z=1,U=110,pad=0):
    """The figure thrown on the ground, in cell pixels; lx, ly: screen shift of the shadow for each unit of height."""
    # The light hangs some 300 above him: what is high and far out throws its shadow a little further out.
    far=300/(300-np.clip(v[:,2],0,150));v=v*np.stack([far,far,np.ones_like(far)],1)
    t=-d*tau/16;x=v[:,0]*cos(t)-v[:,1]*sin(t);y=v[:,0]*sin(t)+v[:,1]*cos(t);h=np.maximum(v[:,2],0)
    X=(55+pad+cam[1]+x+lx*h)*Z;Y=(85+pad+cam[2]-y*s35+ly*h)*Z;im=Image.new('L',(U*Z,U*Z));g=ImageDraw.Draw(im);p=np.stack([X,Y],1)
    for q in f: g.polygon([tuple(p[i]) for i in q],fill=1)
    return np.asarray(im).astype(bool)
if __name__=='__main__':
    c=cell(byid[6][4]['frames'][4])[0];print(c.shape,np.unique(c[...,3]),np.unique(c[(c[...,3]>0)&(c[...,3]<255)].reshape(-1,4),axis=0)[:3])
    J=[(6,4),(3,0)];M={j:verts(*j) for j in J};best=[]
    def score(lx,ly):
        r=[]
        for a,k in J:
            for d in (0,3,6,9,12,15):
                c=cell(byid[a][d]['frames'][k])[0];body=c[...,3]==255;sh=(c[...,3]>0)&~body
                n=shade(*M[a,k],d,lx,ly)&~body;r.append((n&sh).sum()/max((n|sh).sum(),1))
        return float(np.mean(r))
    g=[(score(x,y),x,y) for x in np.arange(-.8,.81,.2) for y in np.arange(-.6,.41,.2)];g.sort(reverse=True);print(g[:4])
    _,x0,y0=g[0];g=[(score(x,y),x,y) for x in x0+np.arange(-.12,.13,.06) for y in y0+np.arange(-.12,.13,.06)];g.sort(reverse=True);print(g[:3])
