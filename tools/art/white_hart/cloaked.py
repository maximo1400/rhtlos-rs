"""The cloaked officer (Officer02-05): the body of ../officer_b/model.py with a cloak hung on it. c0..c98: the points of the cloak, 9 rows from collar to hem, 11 columns from his left front edge round the back to the right."""
import numpy as np
from math import sin
from scipy.spatial import cKDTree
from base_officer import unit,up,smooth
from officer_mh import build as body,joints as officer_joints,allow_margin
CLASP=.1   # height of the clasp over the chest joint
NR,NC=9,11
OUT=1.35
KR,KC=4,4
nc=(NC-1)*KC+1
FOLD=np.resize([.30,.05,-.35,.0,.35,.1,-.30,-.45,.15,.4,-.05,-.35,.2],nc)
FOLD[:2]=FOLD[-2:]=0   # how far each column stands out
LINE=np.resize([.0,.16,.02,.24,.06,.0,.20,.08,.26,.0,.12],nc)                          # the dark stripes of the pleats
RAG=np.resize([.0,.5,-.3,.35,-.45,.55,-.1,.3,-.5],nc)                                    # its uneven hem


def joints(z,job):
    pose=officer_joints(z,job)
    pose['ledge']=job=='36_1'
    return pose


def build(J):
    m=body(J)
    if "c0" not in J: return m
    # The outer clasp replaces the officer's smaller collar pin.
    faces=[(f,k) for f,k in zip(m.f,m.m) if k!='star']
    m.f,m.m=map(list,zip(*faces))
    nb=len(m.v)
    g=np.array([J[f'c{i}'] for i in range(NR*NC)]).reshape(NR,NC,3)
    g=up(up(g,KR,0),KC,1)
    n,c=g.shape[:2]
    N=lambda g:unit(np.cross(np.gradient(g,axis=0),np.gradient(g,axis=1)))
    t=np.linspace(0,1,n)
    g=g+N(g)*(OUT*smooth(0,.12,t)+.25)[:,None,None]
    ext=(.9*smooth(.05,.2,t)+1.7*smooth(.06,.16,t)*(1-smooth(.22,.42,t)))[:,None]
    g[:,0]+=unit(g[:,0]-g[:,1])*ext
    g[:,-1]+=unit(g[:,-1]-g[:,-2])*ext
    g[-1]+=unit(g[-1]-g[-2])*(.7+RAG)[:,None]
    g=g+N(g)*(FOLD[None]*(.15+1.*smooth(.25,.9,t))[:,None]*smooth(.05,.2,t)[:,None])[...,None]
    # Flare the lower folds without shifting the top of the cape.
    across=m.torso[1]
    side=np.linspace(-1,1,c)
    g+=1.9*(t[:,None]**2*np.sin(side*np.pi*.67))[...,None]*across
    if J.get('ledge'):
        # Draw the swinging hem in toward the trailing boot over the ledge.
        g+=.24*(J['anR']-g)*t[:,None,None]**3
    if min(J['anL'][2],J['anR'][2])>-.8: g[...,2]=np.maximum(g[...,2],.3)
    # Keep only cloth and armour inside the cape. Leave the head and sword free.
    V=np.asarray(m.v)
    covered=np.zeros(nb,bool)
    for face,mat in zip(m.f,m.m):
        if mat in ('mail','skirt','sleeve','belt','plate','cuff','hem'):
            covered[list(face)]=True
    k=np.flatnonzero(covered)
    q=g[:,2:-2].reshape(-1,3)
    normals=N(g)[:,2:-2].reshape(-1,3)
    distance,index=cKDTree(q).query(V[k])
    penetration=((V[k]-q[index])*normals[index]).sum(-1)
    hit=(penetration>-.75)&(distance<3.6)
    V[k[hit]]-=normals[index[hit]]*(penetration[hit]+.75)[:,None]
    m.v[:nb]=list(V)
    w=np.linspace(-16,16,c)
    rest=np.stack(np.broadcast_arrays(w[None],0*t[:,None],-47*t[:,None]),-1)
    dz=np.gradient(g,axis=0)
    lie=1-np.abs(dz[...,2])/np.maximum(np.linalg.norm(dz,axis=-1),1e-6)
    e=np.abs(np.linspace(-1,1,c))
    def dark(i,j):   # pleats in the lower part, long soft arcs across the shoulders, darker towards the front edges
        s=t[i]
        arc=.16*max(0,sin((s*30+3.2*e[j]**2*3)))**3*smooth(.1,.2,s)*(1-smooth(.35,.55,s))
        return LINE[j]*smooth(.3,.6,s)*1.1+arc+.10*smooth(.55,1,e[j])-.18*lie[i,j]*(s>.15)-.04
    nf,nv=len(m.f),len(m.v)
    m.line=.3
    m.sheet(g,lambda i,j:'fur' if i<4 or (j in (0,c-2) and i<n-4) else 'vine' if i>=n-4 else 'cloak','lining','edge',.55,dark,rest)
    C=m.torso[0]
    for i in range(nf,len(m.f)):   # no bright seam where the fronts lie over it
        if m.m[i]=='edge' and all((q-nv)//(2*c)<.24*n for q in m.f[i]): m.m[i]='cloak'
    return add_mantle(m,g,V[k]-C)


def add_mantle(m,g,B):
    """Fit the fur to the upper body in the same frame as the head."""
    C,x,y,z=m.torso
    ba,bh=np.arctan2(B@x,B@y),B@z
    br=np.hypot(B@x,B@y)
    ok=br<11.5
    ba,bh,br=ba[ok],bh[ok],br[ok]
    nq,nk=21,9
    E0=g[2:9]-C
    eL,eR=[float(np.median(np.arctan2(E0[:,j]@x,np.maximum(E0[:,j]@y,-3)))) for j in(0,-1)]
    eL,eR=np.clip(eL,-2.1,-.9)-.2,np.clip(eR,.9,2.1)+.2
    th=np.linspace(eR,eL,nq)
    lo=CLASP-3.65*np.clip(np.abs(th)/1.5,0,1)**1.5
    hi=3.55+.52*np.clip(np.abs(th)/1.2,0,1)
    H=hi+(lo-hi)*np.linspace(0,1,nk)[:,None]
    dth=np.abs(th[None,:,None]-ba)
    dh=np.abs(H[...,None]-bh)
    r=np.where((dth<.3)&(dh<1.5),br,0).max(-1)
    r=np.maximum(r,np.interp(H,(-4,1,3),(5.4,4.8,3.4)))
    r=np.maximum.accumulate(r,0)
    for _ in range(2):
        e_=np.pad(r,1,'edge')
        r=np.maximum(r*.6,(e_[:-2,1:-1]+e_[2:,1:-1]+e_[1:-1,:-2]+e_[1:-1,2:]+2*r)/6)
    r=r+.75+.18*np.sin(np.arange(nq)*1.9)*np.linspace(0,1,nk)[:,None]
    G=C+(np.sin(th)[None]*r)[...,None]*x+(np.cos(th)[None]*r)[...,None]*y+H[...,None]*z
    rest_=np.stack(np.broadcast_arrays(-th[None]*7+30,0*H,H),-1)
    G=up(up(G,2,0),2,1)
    rest_=up(up(rest_,2,0),2,1)
    m.line=.25
    # Raised fur roll with grooves that follow the drape.
    a=np.linspace(0,1,len(G))[:,None]
    b=np.linspace(-1,1,G.shape[1])[None,:]
    loft=.19+.49*np.sin(a*np.pi)+.12*np.sin(51*b+4*a)+.07*np.cos(71*b-3*a)
    G+=unit(np.cross(np.gradient(G,axis=0),np.gradient(G,axis=1)))*loft[...,None]
    m.sheet(G,'fur','lining','fur',.7,lambda i,j:.14*(i%7==2),rest_)
    p=C+z*(CLASP+1.65)+y*(r[-1,nq//2]+1.62)
    m.line=.07
    for axis,side,length in [(x,z,1.94),(z,x,2.22)]:
        m.tube('star',[p+(axis*length-y*1.04*(axis is z))*t for t in (-1,0,1)],
               [.04,.57,.04],5,side)
    return m

figure=build
