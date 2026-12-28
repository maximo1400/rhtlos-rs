"""A townswoman in veil and gown, built round the fitted joints (the manner of robin/model.py). x right, y forward, z up; 1 = one original pixel."""
from math import cos,sin,pi,tau,radians
import numpy as np
A=lambda *v:np.array(v,float)
def unit(v): return v/max(np.linalg.norm(v),1e-9)
def lerp(a,b,t): return a+(b-a)*t
# Flat faces round a part. A face, not a corner, looks to the side and to the front.
FACES={}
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
BANDS=(5.1,5.6)   # places of the hem bands on the rings
def figure(J):
 m=Mesh();m.at={};p=J['pelvis'];c=J['chest'];z=unit(c-p);y=unit(np.cross(z,J['shR']-J['shL']));x=np.cross(y,z)
 hx=J['hiR']-J['hiL'];v=unit(np.cross(z,hx));m.ref=(-z,x);m.line=.2
 # ---- gown: rings along the middle of the legs, as wide as the legs stand apart, trailing a little behind
 hi=(J['hiL']+J['hiR'])/2;kn=(J['knL']+J['knR'])/2;an=(J['anL']+J['anR'])/2;d0=unit(kn-hi);d1=unit(an-kn)
 path=[lerp(p,c,.6),lerp(p,c,.36),lerp(p,c,.05),lerp(hi,kn,.55),kn,lerp(kn,an,.5),an-d1*1.3,an+d1*1.9]
 a_,k_,b_=path[3:6];path[3:6]=[a_+(k_-a_)*.12-(a_-path[2])*.05,.27*a_+.46*k_+.27*b_,b_+(k_-b_)*.12]   # cloth rounds the knee
 R_=[(4.4,3.5),(5.6,4.7),(6.5,5.6),(7.0,6.5),(7.3,7.3),(7.8,8.3),(8.4,9.2),(8.7,9.7)];legs=[None,None,0,.6,1,1.55,2,2.1];rings=[];slant=[]
 for i,(o,(w,d),l) in enumerate(zip(path,R_,legs)):
  e=np.zeros(3),np.zeros(3)
  t=unit(path[min(i+1,7)]-path[max(i-1,0)]);X=unit(hx-t*(hx@t));Y=unit(np.cross(X,t)) ;Y=Y if Y@v>=0 or abs(Y@v)<.15 else -Y
  if l is not None:
   h=[lerp(J['hi'+s],J['kn'+s],l) if l<=1 else lerp(J['kn'+s],J['an'+s],min(l-1,1)) for s in 'LR'];q=(h[1]-h[0])/2;w=max(w,.55*w+abs(q@X)*1.05);d=max(d,.62*d+abs(q@Y)*1.05)
   o=o-Y*(.25*l*l);g=np.array((q@X,q@Y));g=g/max(np.linalg.norm(g),2.5);e=t*np.clip(q@t,-6,6)*g[0]*min(l/2,1),t*np.clip(q@t,-6,6)*g[1]*min(l/2,1)   # the hem hangs over each foot at its own height
  rings.append((o,X*w,Y*d));slant.append(e)
 mv=lambda i,a:slant[i][0]*cos(a)+slant[i][1]*sin(a)
 F_=lambda i,a:1+min(i/6,1)*(.035*sin(7*a+.6)+.025*sin(11*a+2))
 m.at['gown']=len(m.v)
 m.loft('gown',rings[:7],28,closed=False,shape=F_,move=mv,dark=lambda t,a:min(1,t*2.5)*(.24*max(0,sin(7*a+2.2))**2+.1*max(0,sin(11*a+.5))**3))
 m.loft('under',rings[6:],28,closed=True,move=lambda i,a:mv(i+6,a),shape=lambda i,a:F_(6,a)*(.97 if i==0 else 1))
 for t in BANDS:
  i=int(t);q=lambda t:tuple(lerp(np.array(rings[int(t)][k]),np.array(rings[min(int(t)+1,7)][k]),t-int(t)) for k in range(3))
  a_,b_=q(t),q(t+(.36 if t%1<.3 else .3));m.loft('band',[(a_[0],a_[1]*1.02,a_[2]*1.02),(b_[0],b_[1]*1.02,b_[2]*1.02)],28,closed=False,move=lambda i_,a:(1-t%1)*mv(i,a)+t%1*mv(min(i+1,7),a),shape=lambda i_,a:F_(i,a))
 # ---- body
 def loft(t,o,ax,rs,n=10,**kw):
  X,Y,Z=ax;m.loft(t,[(o+Z*h+Y*off,X*w,Y*d) for h,w,d,off in rs],n,**kw)
 L=np.linalg.norm(c-p)
 loft('bodice',c,(x,y,z),[(-.62*L,4.2,3.4,0),(-.4*L,4.7,3.8,.2),(-3.2,5.3,4.1,1.0),(-1.2,5.5,3.9,.8),(.5,5.2,3.2,.2),(1.3,3.0,2.4,0)],16)
 loft('belt',lerp(p,c,.52),(x,y,z),[(-.7,5.35,4.5,0),(.55,5.0,4.2,0)],14)
 loft('neckline',c,(x,y,z),[(.1,4.7,3.5,.3),(1.0,3.9,3.1,.3),(1.6,2.4,2.1,.3)],14)
 for s in 'LR':
  sh,e,w,g=[J[l+s] for l in ('sh','el','wr','ha')];sh=lerp(sh,c,.08)
  m.at['up'+s]=len(m.v);m.tube('shoulder',[sh,lerp(sh,e,.32)],[1.95,2.05],8);m.tube('sleeve',[lerp(sh,e,.28),lerp(sh,e,.6),e],[1.85,1.75,1.6],8)
  m.at['lo'+s]=len(m.v);m.tube('sleeve',[e,lerp(e,w,.5),w],[1.6,1.65,1.45],8)
  m.at['ha'+s]=len(m.v);m.tube('hand',[w,lerp(w,g,.43),g],[1.2,1.4,.9],7)
 m.at['rest']=len(m.v)
 # ---- head and veil
 o=J['head'];Y=unit(J['face']);X=unit(np.cross(Y,z));Z=np.cross(X,Y);ax=X,Y,Z
 m.tube('skin',[c,o],[1.9,1.7],8)
 m.at['head']=len(m.v)
 loft('skin',o,ax,[(-3.9,1.2,1.3,1.5),(-2,2.1,2.4,.95),(.8,2.5,2.9,.4),(2.8,2.0,2.3,0)],10)
 loft('veil',o,ax,[(-6.4,4.6,2.6,-1.9),(-4.2,3.9,2.8,-1.5),(-2.0,3.2,2.9,-1.0),(.6,3.15,3.3,-.55),(2.4,2.75,3.15,-.4),(3.6,1.8,2.1,-.35),(4.1,.5,.6,-.3)],18,shape=lambda i,a:1+(.05*sin(8*a) if i<3 else 0),move=lambda i,a:(Z*(3.1*max(0,sin(a))**2) if i==2 else Z*(6.0*max(0,sin(a))**2)-Y*(1.4*max(0,sin(a))**2) if i==1 else Z*(8.6*max(0,sin(a))**2)-Y*(1.8*max(0,sin(a))**2) if i==0 else 0))
 for q in [-1,1]:m.oval('eye',o+X*q*.95+Y*3.05-Z*.2,ax,(.3,.2,.2),5,3)
 loft('skin',o,ax,[(-1.6,.42,.4,3.0),(-1.1,.45,.5,3.2),(.2,.28,.3,3.0)],6)
 m.tube('lip',[o+q*X*.6+Y*2.95-Z*2.3 for q in (-1,1)],.14,4)
 return m
build=figure
