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
def body(J,mesh_type=Mesh):
 m=mesh_type();m.at={};m.line=.36
 world=A(0,0,1)
 p=J['pelvis'];c=J['chest'];Z=unit(c-p);x=unit(J['shR']-J['shL']);y=unit(np.cross(Z,x));x=np.cross(y,Z)
 u=unit(J['hiR']-J['hiL']);v=unit(np.cross(Z,u));u=np.cross(v,Z)
 m.ref=(-Z,x)
 def loft(mat,o,ax,rings,n=8,**kw):
  a,b,h=ax
  m.loft(mat,[(o+h*z+b*off,a*w,b*d) for z,w,d,off in rings],n,**kw)
 for s in 'LR':
  m.at['leg'+s]=len(m.v)
  b,k,a,t=[J[h+s] for h in ('hi','kn','an','to')]
  m.tube('hose',[b,lerp(b,k,.55),lerp(b,k,.71),k,lerp(k,a,.39)],[1.68,1.86,2.12,2.32,1.86],paint=lambda i,a:'back' if i<3 else 'hose')
  m.tube('boot',[lerp(k,a,.29),lerp(k,a,.44),lerp(k,a,.85),a],[2.08,1.96,1.54,1.7])
  m.tube('cuff',[lerp(k,a,.235),lerp(k,a,.29),lerp(k,a,.44)],[2.25,2.29,2.11],8)
  m.tube('cuff',[lerp(k,a,.43),lerp(k,a,.51)],[2.01,1.89],8)
  f=unit(t-a);r=unit(np.cross(f,unit(k-a)*.72+world*.28));h=np.cross(r,f)
  shoe=[(-2,1.25,.87,0),(-1,1.8,1.45,.28),(1,1.91,1.25,.08),(4,1.76,.89,-.34),(6.4,1.31,.69,-.56),(8.15,.32,.28,-.86)]
  shoe_start=len(m.v)
  for mat in ['shoe','sole']:
   m.loft(mat,[(a+f*l+h*(z if mat=='shoe' else -1.27),r*w,-h*(hh if mat=='shoe' else .23)) for l,w,hh,z in shoe],8)
  if 'gear' in J and J['gear'][2]==1:
   for point in m.v[shoe_start:]:point[2]=max(0.,point[2])
  sh,e,w,g=[J[h+s] for h in ('sh','el','wr','ha')]
  m.at['up'+s]=len(m.v)
  m.tube('hood',[sh,lerp(sh,e,.46),lerp(sh,e,.6)],[1.75,2.25,2.07])
  m.tube('band',[lerp(sh,e,.52),lerp(sh,e,.76)],[2.26,2.21],8)
  m.tube('sleeve',[lerp(sh,e,.71),e],[2.01,1.87])
  m.at['lo'+s]=len(m.v)
  m.tube('sleeve',[lerp(e,w,-.07),lerp(e,w,.4),lerp(e,w,.84),w],[1.82,1.96,1.75,1.32],8)
  m.line=.2
  m.at['ha'+s]=len(m.v)
  m.tube('hand',[w,lerp(w,g,.36),lerp(w,g,.83),g],[1.34,1.69,1.55,1.05],8)
  m.line=.36
 m.at['body']=len(m.v)
 if 'gear' in J and J['gear'][2]==2:
  # The loop droops between the two fists while he binds a captive.
  l,r=[lerp(J['wr'+s],J['ha'+s],.63) for s in 'LR']
  curve=[lerp(l,r,t)+(y*3.7-world*3.8)*sin(pi*t) for t in np.linspace(0,1,9)]
  m.tube('lace',curve,.37,5)
  m.tube('lace',[r,r+y*1.6-world*2.7,r+y*1.4-world*5.9,r+y*.25-world*7],.31,5)
 # Skirt flares along the stride.
 mid=(J['knL']+J['knR'])/2-p
 down=unit(-Z*.38+.62*unit(mid));across=unit(np.cross(down,u));side=np.cross(across,down)
 def hem(i,a):
  d=J['knR' if cos(a)>0 else 'knL']-p-mid
  return down*(.46*sin(5*a)+.28*cos(9*a))*(i==0)+(1-i/3)*.42*(d-u*d.dot(u))*abs(cos(a))
 def skirt(mat,rings,n,**kw):
  m.loft(mat,[(p+down*h if h>0 else p-Z*h,unit(lerp(u,side,max(0,h/10)))*w,unit(lerp(v,-across,max(0,h/10)))*d) for h,w,d in rings],n,move=hem,**kw)
 skirt('trim',[(8.73,6.72,4.96),(7.15,6.57,4.73),(3,4.95,3.94),(0,4.89,3.89)],16,closed=False)
 skirt('crease',[(7.0,6.3,4.5),(6.6,6.3,4.5)],16)   # the dark inside, seen when he lies
 def stripe(i,a):
  if sin(a)<-.24:return 'back'
  return 'stripe' if int(a*48/tau) in (0,1,4,7,8,10,13,16,17,20,23,25,26,29,32,33,36,39,40,43,46) else 'ochre'
 skirt('skirt',[(7.53,6.74,5.01),(4.2,6.06,4.71),(.45,5.12,4.24),(-2.2,5.01,4.1)],48,paint=stripe)
 m.loft('skirt',[(lerp(p,c,t),unit(lerp(u,x,t))*w,unit(lerp(v,y,t))*d) for t,w,d in [(0,5.1,4.26),(.29,5.07,4.32),(.72,5.47,4.5),(1,5.2,4.06)]],48,paint=stripe)
 loft('belt',p,(u,v,Z),[(1.65,5.48,4.72,0),(3.27,5.43,4.63,0)])
 m.line=.18
 loft('pouch',p-u*4.04+v*4.2,(u,v,Z),[(-2,2.18,1.85,0),(1,2.54,2.08,0),(3,2.22,1.72,0)])
 m.tube('cuff',[p+v*4.61+u*q+Z*2.45 for q in (-.88,.88)],.4,4)
 # Hammer suspended over his right thigh.
 o=p+u*4.02+v*4.25+Z*3.05;axis=unit(.67*v-.74*u-.28*Z)
 end=o+u*1.3-Z*8.7
 if 'gear' in J and J['gear'][0]:
  o=J['hammer'];axis=unit(J['edge']-o);grip=lerp(J['wrR'],J['haR'],.56);end=grip+unit(grip-o)*2.2
 m.tube('wood',[o,end],[.48,.58],6)
 if not J.get('gear',[0])[0]:
  axis=axis*.72
  m.tube('beltmetal',[o-axis*2.65,o-axis*.6,o+axis*1.6,o+axis*2.75],[.55,.69,.7,.82],4)
 else:m.tube('metal',[o-axis*2.65,o-axis*.6,o+axis*1.6,o+axis*2.75],[.74,.94,.98,1.16],4)
 if hasattr(m,'costume'):
  m.costume(J,x,y,Z,u,v)
  return m
 m.line=.3
 loft('cape',c,(x,y,Z),[(-3.52,8.39,5.68,-.56),(-1.25,8.24,5.42,-.53),(2.28,4.55,4.39,-.72)],16,move=lambda i,a:Z*(-1.24*max(0,-sin(a))**4+.44*cos(5*a) if i==0 else 0))
 loft('hood',c,(x,y,Z),[(.65,3.79,3.42,-.18),(3.05,4.06,3.96,-.64)],12,move=lambda i,a:-Z*.77*max(0,sin(a)))
 m.line=.14
 for q in [-1,1]:
  m.tube('crease',[c+x*q*1.24+y*4.92-Z*2.77,c+x*q*.74+y*4.54-Z*9.98],.41,4)
 for i,h in enumerate((2.7,4.6,8.1,10.6)):
  b=c+y*(5.11-.049*h)-Z*h
  m.tube('belt',[b-x*2.25,b+x*2.25],.58,4)
  m.tube('lace',[b-x*1.2+y*.41,b+x*.8+y*.41],.34,4)
  m.tube('brass',[b+x*.9+y*.38-Z*.55,b+x*.9+y*.38+Z*.55],.26,4)
 o=J['head'];Y=unit(J['hdf']-o);Z=unit(J['hdu']-o);X=unit(np.cross(Y,Z));ax=(X,Y,Z)
 o=o+Z*.4
 m.tube('skin',[c,o],[2.34,2.16],8)
 start=len(m.v);m.at['head']=start
 loft('scalp',o,ax,[(-4.38,1.64,1.7,1.66),(-2.2,2.6,3.05,.77),(.85,3.1,3.6,.36),(3.1,2.86,3,.05),(4.35,1.8,2,0),(4.69,.97,1.2,0)],10,paint=lambda i,a:"scalp" if i>=4 else "skin")
 m.line=.19
 for q in [-1,1]:
  # Tufts stand out sideways and reach the top of the skull, flat above
  loft('hair',o+X*q*3.2-Y*.35,ax,[(-1.0,.9,1.8,-.4),(.2,1.7,2.4,-.3),(1.8,2.15,2.6,-.3),(3.0,2.05,2.5,-.3),(3.6,1.5,2.0,-.35)],8,move=lambda i,a:X*q*(.3 if i==2 else 0)+Z*(.35*cos(3*a) if i<2 else .2*cos(4*a)))
  m.line=.1
  m.oval('skin',o+X*q*3.07+Y*1.4-Z*.67,ax,(.57,.67,.94),6,4)
  m.oval('eye',o+X*q*1.14+Y*3.72+Z*.05,ax,(.31,.22,.31),6,4)
  m.tube('beard',[o+X*q*.48+Y*3.9+Z*.75,o+X*q*1.96+Y*3.18+Z*.98],[.24,.18],5)
  m.line=.23
 loft('hair',o,ax,[(-.2,2.8,.9,-2.4),(.6,3.7,1.4,-2.2),(2.4,3.6,1.7,-1.9),(3.5,3.0,1.7,-1.6),(4.3,1.9,1.1,-1.5)],12)
 m.line=.09
 loft('skin',o,ax,[(-1.42,.57,.53,3.76),(-.9,.68,.75,3.96),(.56,.36,.32,3.68)],6)
 loft('beard',o,ax,[(-4.89,1.13,.82,2.36),(-3.79,1.99,1.25,2.51),(-2.95,1.77,1.08,2.72)],10)
 m.tube('eye',[o+X*q*.88+Y*3.88-Z*2.46 for q in [-1,1]],.16,5)
 m.v[start:]=list(o+.9*(np.array(m.v[start:])-o)+np.outer((np.array(m.v[start:])-o)@Z,Z)*.12)
 return m

def figure(J,mesh_type=Mesh):
 mode=int(J.get('gear',[0,0])[1])
 if not mode:return body(J,mesh_type)
 m=Mesh() if mode in (1,4) else body(J,mesh_type)
 m.ref=(A(0,0,1),A(1,0,0));m.line=.18
 rng=np.random.default_rng(20)
 def leaf(p,w):
  a=rng.uniform(0,tau);x=A(cos(a),sin(a),rng.uniform(-.56,.56))*w;y=A(-sin(a),cos(a),rng.uniform(-.4,.4))*w*.58
  n=len(m.v);m.v.extend([p+x,p+y,p-x,p-y,p+A(0,0,w*.43)])
  mat=rng.choice(['hood','ochre','pouch','shoe','crease','lace'],p=[.16,.34,.23,.16,.05,.06])
  for i in range(4):m.f.append((n+i,n+(i+1)%4,n+4));m.m.append(mat)
 if mode==4:
  for i in range(760):
   a=rng.random()*tau;r=rng.random()**.56*(1+.055*sin(7*a)+.06*sin(13*a))
   x,y=23*r*cos(a),25*r*sin(a)-4
   leaf(A(x,y,.9+9*(1-r**1.5)*rng.random()),rng.uniform(1.92,3.11))
 else:
  z=[0,51,40,24,0,11][mode]
  rings=[(0,10.3),(z*.13,10.65),(z*.73,8.95),(z*.91,7.74),(z,4.83)]
  base=len(m.f)
  m.loft('ochre',[(A(0,-1,h),A(w,0,0),A(0,w*.78,0)) for h,w in rings],24,shape=lambda i,a:1+.056*sin(11*a+i),paint=lambda i,a:'pouch' if i==1 else 'ochre')
  # The cloak opens in front as it falls.
  opening={1:0,2:1.12,3:1.27,5:.86}[mode]
  for i in reversed(range(base,base+96)):
   if sin(((i-base)%24+.5)*tau/24)>cos(opening):
    del m.f[i];del m.m[i]
  for i in range(int(z*12+80)):
   a=rng.random()*tau;h=rng.random()*z
   if sin(a)>cos(opening):continue
   w=np.interp(h,*zip(*rings))
   leaf(A(w*cos(a),-1+w*.78*sin(a),h),rng.uniform(.76,1.55))
 return m

def build(J,mesh_type=Mesh):
 m=figure(J,mesh_type)
 # Loose leaves use their local coordinates as texture coordinates.
 while len(m.t)<len(m.v):
  i=len(m.t);m.t.append(tuple(m.v[i]));m.d.append(0.);m.w.append(.15)
 return m
