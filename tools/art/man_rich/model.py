"""Stuteley in the original's costume, built round the fitted joints (the manner of robin/model.py). x right, y forward, z up; 1 = one original pixel."""
from math import cos,sin,pi,tau,radians
import numpy as np
A=lambda *v:np.array(v,float)
def unit(v): return v/max(np.linalg.norm(v),1e-9)
def lerp(a,b,t): return a+(b-a)*t
# Flat faces round a part. A face, not a corner, looks to the side and to the front.
FACES={'hose':6,'sleeve':6,'boot':6,'cuff':6,'skirt':8,'panel':8,'trim':8,'tunic':8,'cape':8,'belt':8,'bracer':6,'strap':6,'leather':6,'pouch':4,'hand':4,'sole':4,'hair':8}
def flat(n,a): return 1.03*(pi/n/sin(pi/n)*cos(pi/n))**.0*(1+.35/n)*cos(pi/n)**.6/cos((a+pi/n)%(tau/n)-pi/n)
class Mesh:
    def __init__(s): s.v=[];s.f=[];s.m=[];s.t=[];s.d=[];s.w=[];s.k=0;s.line=.55   # d: painted shade, 0..1; w: width of the dark outline; line: the width in use
    def loft(s,mat,rings,sides=20,closed=True,shape=None,dark=None,length=None,move=None,paint=None):
        n0=len(s.v);s.k+=1;far=0;o=s.k*17.3;F=FACES.get(mat)
        if F: sides=2*F*max(1,round(sides/(2*F)))
        for i,(p,x,y) in enumerate(rings):
            rr=max(np.linalg.norm(x),np.linalg.norm(y));far+=np.linalg.norm(p-rings[i-1][0]) if i else 0
            for j in range(sides):
                a=tau*j/sides;k=(shape(i,a) if shape else 1)*(flat(F,a) if F else 1)
                s.v.append(p+x*cos(a)*k+y*sin(a)*k+(move(i,a) if move else 0));s.t.append((o+rr*cos(a),rr*sin(a),far if length is None else length*i/(len(rings)-1)));s.d.append(dark(i/(len(rings)-1),a) if dark else 0.);s.w.append(s.line)
                if i: b=n0+i*sides;l,r=b+j,b+(j+1)%sides;s.f.append((l-sides,r-sides,r,l));s.m.append(paint(i,a+pi/sides) if paint else mat)
        if closed:
            for r0,rev in ((n0,1),(n0+(len(rings)-1)*sides,0)):
                c=len(s.v);s.v.append(np.mean(s.v[r0:r0+sides],0));s.t.append(tuple(np.mean(s.t[r0:r0+sides],0)));s.d.append(s.d[r0]);s.w.append(s.line)
                for j in range(sides):
                    q=(r0+j,r0+(j+1)%sides,c);s.f.append(q[::-1] if rev else q);s.m.append(mat)
    def frame(s,z):
        """The side axis of a part along z: that of the body (ref: axis, side) turned the shortest way, so folds and texture never jump between frames."""
        a,v=s.ref;h=a+z;k=1+a.dot(z)
        if k<1e-3: h=np.cross(a,v);x=v
        else: x=v-h*h.dot(v)/k+2*a.dot(v)*z
        x=x-z*x.dot(z);return unit(x)
    def oval(s,mat,p,ax,r,sides=16,n=8):
        x,y,z=ax
        s.loft(mat,[(p-z*r[2]*cos(pi*i/n),x*r[0]*max(sin(pi*i/n),.02),y*r[1]*max(sin(pi*i/n),.02)) for i in range(n+1)],sides)
    def tube(s,mat,pts,rad,sides=12,flat=None,up=None,shape=None,**kw):
        pts=[np.asarray(p,float) for p in pts];R=[];x=None
        for i,p in enumerate(pts):
            z=unit(pts[min(i+1,len(pts)-1)]-pts[max(i-1,0)])
            x=unit(np.cross(up,z)) if up is not None else s.frame(z) if x is None else unit(x-z*x.dot(z))
            y=np.cross(z,x);r=rad[i] if hasattr(rad,'__len__') else rad
            rx,ry=(r if hasattr(r,'__len__') else (r,r));R.append((p,x*rx,y*ry))
        s.loft(mat,R,sides,shape=shape,**kw)

def joints(z,key):return dict(zip(z['names'],z[key]))
def figure(J):
 m=Mesh();m.at={};p=J['pelvis'];c=J['chest'];z=unit(c-p);y=unit(np.cross(z,J['shR']-J['shL']));x=np.cross(y,z)
 v=unit(np.cross(z,J['hiR']-J['hiL']));u=np.cross(v,z);m.ref=(-z,x);m.line=.2
 def loft(t,o,ax,rs,n=10,**kw):
  X,Y,Z=ax;m.loft(t,[(o+Z*h+Y*off,X*w,Y*d) for h,w,d,off in rs],n,**kw)
 for s in 'LR':
  m.at['leg'+s]=len(m.v)
  b,k,a,t=[J[l+s] for l in ('hi','kn','an','to')]
  m.tube('hose',[b,lerp(b,k,.64),k,lerp(k,a,.43),a],[2.58,2.28,1.95,2.13,1.55],8)
  m.tube('boot',[lerp(k,a,.66),lerp(k,a,.74),a],[2.13,1.96,1.59],8)
  f=unit(t-a);r=unit(np.cross(f,unit(k-a)));h=np.cross(r,f)
  m.loft('boot',[(a+f*l+h*j,r*w,-h*d) for l,w,d,j in [(-2,1.29,.97,0),(0,1.86,1.52,.17),(3,1.81,1.05,-.23),(6,1.52,.8,-.4),(9.1,1.07,.77,-.47)]],8)
  sh,e,w,g=[J[l+s] for l in ('sh','el','wr','ha')]
  m.at['up'+s]=len(m.v)
  m.tube('band',[sh,lerp(sh,e,.4),lerp(sh,e,.62)],[2.15,2.42,2.25],8)
  m.tube('sleeve',[lerp(sh,e,.5),e],[2.1,1.86],8)
  m.at['lo'+s]=len(m.v)
  m.tube('sleeve',[e,lerp(e,w,.5),w],[1.71,1.76,1.43],8)
  m.tube('cuff',[lerp(e,w,.76),w],[1.74,1.62],8)
  m.at['ha'+s]=len(m.v)
  m.tube('hand',[w,lerp(w,g,.43),g],[1.45,1.68,1.12],7)
 m.at['rest']=len(m.v)
 m.loft('tunic',[(lerp(p,c,t),unit(lerp(u,x,t))*w,unit(lerp(v,y,t))*d) for t,w,d in [(0,5.8,4.61),(.37,5.35,4.32),(.76,6.23,5.06),(1,6.04,4.41)]],16)
 down=unit(-.5*z+.5*unit((J['knL']+J['knR'])/2-p))
 sw=min(4.5,.42*max([max(0,abs((lerp(p,J['kn'+q],.75)-p)@v)-2.2) for q in 'LR']))
 m.loft('tunic',[(p+down*h,u*w,v*d) for h,w,d in [(6.4,6.85,5.19+sw),(3.3,6.6,5.11+.6*sw),(-.3,5.9,4.88),(-3.7,5.44,4.41)]],16)
 H0=down;m.loft('hem',[(p+down*7.5,u*7.25,v*(5.55+sw)),(p+down*6.1,u*7.1,v*(5.4+sw))],16)
 m.loft('pouch',[(p+z*2.6-u*2.4+v*4.9,u*.8,v*.5),(p+z*1.2-u*2.4+v*5.3,u*1.15,v*.75),(p-z*1.1-u*2.4+v*5.4,u*1.05,v*.7),(p-z*2-u*2.4+v*5.3,u*.4,v*.3)],8)
 loft('belt',p,(u,v,z),[(2.4,5.91,4.9,0),(4,5.87,4.83,0)])
 loft('mantle',c,(x,y,z),[(-3.3,9.1,5.85,-.16),(-1.3,8.7,5.75,-.23),(.6,6.4,4.9,-.3),(1.9,4.2,3.8,-.37)],20,shape=lambda i,a:1+(.05*sin(7*a) if i==0 else 0),move=lambda i,a:z*(-1.33*abs(sin(a))**5 if i==0 else 0))
 o=J['head'];Y=unit(J['face']);X=unit(np.cross(Y,z));Z=np.cross(X,Y);ax=X,Y,Z
 m.tube('skin',[c,o],[2.74,2.08],8)
 m.at['head']=len(m.v)
 loft('skin',o,ax,[(-4.5,1.4,1.5,1.6),(-2,2.4,2.7,.86),(1,2.8,3.3,.28),(3.2,2.2,2.6,0)],10)
 loft('hair',o,ax,[(-2.6,2.95,3.1,-.75),(.5,3.2,3.55,-.35),(2.5,2.95,3.3,-.35),(3.75,1.75,2.1,-.2),(4.1,.5,.6,-.2)],20,shape=lambda i,a:1+.09*sin(5*a+i)+.06*sin(9*a+2*i),move=lambda i,a:Z*(3.42*max(0,sin(a))**2 if i==0 else 0))
 for q in [-1,1]:
  m.oval('eye',o+X*q*1.15+Y*3.55-Z*.24,ax,(.36,.22,.23),5,3)
  m.oval('skin',o+X*q*2.85+Y*.74-Z*.66,ax,(.53,.61,.88),5,3)
 loft('skin',o,ax,[(-1.93,.57,.51,3.57),(-1.27,.64,.66,3.85),(.28,.37,.4,3.52)],6)
 m.tube('lip',[o+q*X*.8+Y*3.53-Z*2.63 for q in (-1,1)],.14,4)
 return m
build=figure
