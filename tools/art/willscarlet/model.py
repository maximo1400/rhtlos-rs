"""Will Scarlet in the original's costume, built round the fitted joints (the manner of robin/model.py). x right, y forward, z up; 1 = one original pixel."""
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
        sides *= getattr(s, "density", 1)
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
def joints(z,k):return dict(zip(z['names'],z[k]))
def figure(J, mesh_type=Mesh):
 m=mesh_type();m.line=.32
 X,Y,Z=np.eye(3);p=J['pelvis'];c=J['chest'];z=unit(c-p);y=unit(np.cross(z,J["shR"]-J["shL"]));x=np.cross(y,z);m.ref=(-z,x)
 gear=J.get("gear",A(0,0,1));special=J.get("special",A(0,0,0))
 if special[1]:
  rng=np.random.default_rng(123)
  for _ in range(530):
   a=rng.uniform(0,tau);r=24*rng.uniform()**.5;p0=(X*cos(a)+Y*sin(a))*r+Z*rng.uniform(-4,2-.15*r)
   m.oval(["leaf","autumn","russet","ochre"][rng.integers(4)],p0,(X,Y,Z),(2.4,1.95,.7),4,2)
  return m
 def rings(mat,origin,R,ax=(x,y,z),**kw):
  a,b,d=ax
  m.loft(mat,[(origin+d*h+b*v,a*w,b*r) for h,w,r,v in R],**kw)
 for s in 'LR':
  b,k,f,o=[J[n+s] for n in ('hi','kn','an','to')]
  m.tube('hose',[b+Z,b*.5+k*.5,k,lerp(k,f,.42)],[2.6,2.2,1.7,1.7])
  v=unit(k-f)
  m.tube('boot',[f-v*.48,f+v*2,f+v*6,f+v*10],[1.77,1.48,1.6,2])
  m.tube('cuff',[f+v*7.7,f+v*8.25,f+v*10.85],[1.95,2.38,2.17])
  for t,r in [(7.85,2.44),(10.2,2.45),(4.5,1.79)]:
   m.tube('band',[f+v*t,f+v*(t+.65)],[r,r-.06])
  a=unit(o-f);u=unit(np.cross(a,Z if z[2]>.65 and abs(a[2])<.8 else v));w=np.cross(u,a)
  m.loft('boot',[(f+a*t+w*h,u*rx,-w*rz) for t,h,rx,rz in [(-1.85,-.35,1.38,1.15),(.5,-.03,1.8,1.55),(3,-.65,1.86,.91),(5.6,-.74,1.63,.82),(6.45,-.8,1,.6)]])
 rings('tunic',p,[(1,5.65,4.05,0),(6,6.15,4.45,0),(12,7.7,4.9,0),(15.4,8.9,4.4,0),(18.2,7.9,3.9,0),(20.3,5.2,3.5,.2),(21.6,3.5,3.1,.5)],dark=lambda t,a:.55*(1-t),paint=lambda i,a:"fold" if i in (2,3) and (int(a*24/tau) in [3,8,15,20] or i==2 and int(a*24/tau) in [4,7]) else "tunic")
 px=unit(J['hiR']-J['hiL']);pz=unit(.65*z+.35*unit(p-(J['knL']+J['knR'])/2));py=unit(np.cross(pz,px));pz=np.cross(px,py)
 spread=abs(J['knL'][1]-J['knR'][1])*.18
 rings('skirt',p,[(-4.9,6.9,5.2+spread,0),(-1,6.4,4.8,0),(3,5.85,4.5,0)],(px,py,pz),paint=lambda i,a:"fold" if int(a*24/tau) in (1,5,9,14,18,22) else "skirt")
 rings('belt',p,[(2,6.22,4.77,0),(3.75,6.16,4.72,0)])
 m.line=.16
 m.tube('gold',[p+4.86*y+z*2.2,p+4.86*y+z*3.55],[(1,.25)]*2,4)
 m.tube('skin',[c,c+.72*(J["head"]-c)],[2.4,1.75],8)
 for q in [-1,1]:
  m.tube('sleeve',[c+x*q*3.6+z*3.4+y*2.2,c+x*q*3.1+z*.5+y*4.5,c+x*q*2.5-z*5+y*4.9,c+x*q*2.6-z*11+y*4.6],[(1.5,.8),(1.5,.7),(1.3,.6),(1.,.4)],6)
 m.tube('leather',[c+z*2+y*3.2,c-z*1+y*4.5,c-z*6+y*4.75,c-z*11.3+y*4.5],[(1.6,.4),(1.7,.4),(1.4,.35),(1.4,.35)],6)
 m.tube('wood',[c-x*1.75+z*2.4+y*4.1,c-x*1.7-z*1+y*5.5,c-x*1.4-z*5.5+y*5.6],.27,5)
 m.line=.31
 for s in 'LR':
  h,e,w,g=[J[n+s] for n in ('sh','el','wr','ha')]
  m.at=getattr(m,'at',{});m.at['up'+s]=len(m.v)
  h=h+.55*x*(1 if s=="R" else -1)+.9*z;v=unit(e-h)
  m.tube('sleeve',[h-v*.9,h+v*2,h+v*6.9],[2.35,2.75,2.6])
  m.tube('gold',[h+v*6.58,h+v*8.05],[2.68,2.55],7)
  m.at['lo'+s]=len(m.v)
  m.tube('leather',[h+v*6,e,lerp(e,w,.42),w],[1.97,2.05,1.88,1.58],7)
  m.tube('cuff',[lerp(e,w,.76),w],[1.78,1.84])
  m.at['ha'+s]=len(m.v)
  m.line=.18;m.tube('hand',[w,lerp(w,g,.38),g,g+.65*unit(g-w)],[1.18,1.58,1.4,.9])
  m.tube('hand',[lerp(w,g,.27)+y,lerp(w,g,.78)+y*1.26],[.65,.5],5);m.line=.31
 m.at['head']=len(m.v)
 # Blond crop, angular jaw and brow
 if special[2]:
  Z=unit(z+.8*Z) if z[2]>.3 else z
  X=unit(np.cross(y,Z));Y=np.cross(Z,X)
 h=J["head"]+.35*Z+.5*Y;ax=(X*.88,Y*.95,Z*1.04)
 rings('skin',h,[(-5.,1.5,1.9,1.3),(-3.4,2.3,2.6,.95),(-1.2,2.75,3.1,.5),(1.2,2.95,3.4,.3),(3,2.3,2.8,.1)],ax,sides=8)
 m.line=.16
 rings('hair',h,[(-2.9,3.2,2.3,-1.5),(-.6,3.6,3.3,-.75),(1.2,3.65,3.75,-.35),(2.9,3.05,3.35,-.4),(4.2,1.7,2,-.5)],ax,move=lambda i,a:Z*max(0,sin(a))**.7*(6. if i==0 else 3.6 if i==1 else 1.25 if i==2 else 0))
 m.tube("lock",[h-3*Y,h-3.05*Y-2.8*Z,h-2.5*Y-4.8*Z],[1.55,1.12,.5],6)
 for q in [-1,1]:
  m.oval('skin',h+X*q*3.-Y*.1-Z*1.4,ax,(.4,.6,.9),6,3)
  m.tube('eye',[h+Y*3.53+X*q*.52-Z*.46,h+Y*3+X*q*1.91-Z*.21],.175,5)
 m.tube('skin',[h+3.35*Y,h+4.16*Y-Z*1.65],[.26,.54],5)
 m.tube('lip',[h+Y*3.45-Z*2.9-X*.74,h+Y*3.45-Z*2.9+X*.74],.12,4)
 m.at['rest']=len(m.v)
 if special[0]>0:
  r=special[0];rings("cloak",p,[(-24*r,10,8,0),(4,13,10,0),(15,14,10,0),(21,8,8,0),(27,4,4,0)])
  if r>.7:return m
 # Kite shield. Clip each painted row against the taper of the lower half.
 if not gear[1]:m.tube("belt",[c-3*z-3*y, c-3*z-6.1*y],[1.75,1.75],8)
 center=c-7.3*y-z*8.15+x*.65
 right=.954*x+.30*z;down=.30*x-.954*z
 if gear[1]:
  center=J["shield"];y=-J["normal"];down=-J["vertical"];right=unit(np.cross(down,y))
 def pt(u,v,t=0):return center+right*u+down*v+y*(.029*u*u+t-.105*v+.092*u)
 def panel(a,b,d,e,mat):
  start=len(m.v)
  for r in [a,b,d,e,a+y,b+y,d+y,e+y]:
   m.v.append(r);m.t.append(tuple((r-center)*.16));m.d.append(-.08 if mat=="rim" else 0);m.w.append(.13)
  for j,face in enumerate([(3,2,1,0),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7)]):
   m.f.append(tuple(start+i for i in face));m.m.append(mat if j==0 or mat=='rim' else 'edge')
 # The inside edge tapers to a point 3 units above the outer tip.
 rows=[(-15.7,5.3,0),(-14.8,7.75,0),(-13.65,8.95,5.5),(-12,9.4,7.4),(-5,9.66,7.66),(1,10,8),(4.5,9,6.8),(9.8,5.62,2.98),(12.65,2.96,.01),(15.6,.14,0)]
 for (v,w,l),(V,W,L) in zip(rows,rows[1:]):
  i=0 if v<-5 else 1 if v<4.5 else 2
  if not l or not L:
   for j in range(-2,2):
    panel(pt(j*w/2,v),pt((j+1)*w/2,v),pt((j+1)*W/2,V),pt(j*W/2,V),'rim')
   continue
  for q in [-1,1]:panel(pt(q*l,v),pt(q*w,v),pt(q*W,V),pt(q*L,V),'rim')
  for j in range(-2,2):
   panel(pt(j*l/2,v),pt((j+1)*l/2,v),pt((j+1)*L/2,V),pt(j*L/2,V),'orange' if (i+(j+2)//2)%2==0 else 'red')
 m.line=.02
 for u,v,r in [(4,-9.5,1.28),(-4.75,0,1.25),(1.97,8.15,.92)]:
  for a,b in [(right,down),(down,right)]:
   t=pt(u,v,-.54)
   m.tube('motif',[t-r*a,t,t+r*a],[.05,.55,.05],4)
 if hasattr(m,'shield_trim'):m.shield_trim(pt,right,down,y)
 if not gear[2]:return m
 m.at['flail']=len(m.v)
 # Flail
 end=J['end'];ball=J['ball'];side='R' if gear[0] else 'L';grip=(J['wr'+side]+J['ha'+side])/2
 m.line=.14;m.tube('wood',[grip-unit(end-grip)*6,end],.68,7)
 m.oval('metal',end,ax,(.9,.9,.9),6,3)
 for i in range(10):
  r=lerp(end,ball,i/10);m.tube('chain',[r,r+unit(ball-end)*1.52],[.36,.29],5)
 m.oval('metal',ball,ax,(2.18,2.18,2.18),8,4)
 for v in [X,Y,Z,-X,-Y,-Z]:m.tube('metal',[ball+v*1.71,ball+v*3.44],[.94,.06],4)
 return m
build=figure
