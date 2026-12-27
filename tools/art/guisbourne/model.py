"""Guisbourne. Axes are anatomical right, forward, up. Units are original pixels."""
from mesh import *
from lion import BODY,TAIL,HOLE
from pathlib import Path
from mathutils import Vector,geometry
waist,depth,hair,cap,arm,thigh,shin,boot,hand=np.load(Path(__file__).with_name('shape.npz'))['radii'].astype(float)
arm*=.83;cap*=.89;thigh*=.84;shin*=.88;boot*=.88;waist*=.94;depth*=.89
FACES.update(hair=8,skin=8)
def joints(z,job):return dict(zip(z['names'],z[job].astype(float)))
def build(J):
 m=Mesh();m.line=.36;up=A(0,0,1);h=J['pelvis'];c=J['chest'];z=unit(c-h)
 x=unit(J['shR']-J['shL']);px=unit(J['hiR']-J['hiL']);y=unit(np.cross(z,x));x=np.cross(y,z);m.ref=(-z,x)
 def ring(t,w,d):
  u=unit(lerp(px,x,np.clip(t,0,1)));v=unit(np.cross(z,u));return lerp(h,c,t),np.cross(v,z)*w,v*d
 # Tapered waist and broad, straight breast, with two narrow gold bindings.
 rows=[(-.395,waist+.5,depth+.36),(-.32,waist+.5,depth+.36),(-.02,waist+.1,depth),(.19,waist-.55,depth-.55),(.28,waist-.65,depth-.64),(.54,6.42,4.56),(.81,7.3,5.04),(.96,7.45,4.55),(1.04,5.22,3.6),(1.10,3.8,3.1)]
 rows=[(t,w*(.94 if t>.4 else 1),d*(.87 if t>.4 else 1)) for t,w,d in rows]
 m.loft(lambda i,a:'hem' if i in (0,8) else 'belt' if i==3 else 'tab',[ring(*r) for r in rows],16)
 m.loft('belt',[ring(.18,5.42,3.65),ring(.26,5.39,3.67)],16)
 m.oval('brass',ring(.22,1,3.77)[0]+ring(.22,1,3.77)[2],(x,y,z),(.93,.38,.82),8,3)
 # Lion stitched to the chest. Reverse horizontal coordinates for the front camera.
 def point(p):
  u=(331-p[0])*.0152;t=.93-(p[1]-198)*.00095
  w,d=[np.interp(t,[r[0] for r in rows],[r[k] for r in rows]) for k in (1,2)]
  o,a,b=ring(t,w,d);return o+a*u/w+b*(flat(8,0)-max(0,abs(u)/w-.39)*.88+.064)
 for loops in [[BODY,HOLE],[TAIL], [[(302,242),(243,236),(235,268),(286,290),(310,275)]]]:
  polys=[[Vector((a,b,0)) for a,b in loop] for loop in loops];points=sum(polys,[])
  for tri in geometry.tessellate_polygon(polys):
   ii=len(m.v)
   for k in tri:
    p=point(points[k]);m.v.append(p);m.w.append(0);m.d.append(0);m.t.append(tuple(points[k]*.01))
   m.m.append('lion');m.f.append((ii,ii+1,ii+2))
 for s,q in [('L',-1),('R',1)]:
  a,e,w,f,b,k,r,o=[J[n+s] for n in ['sh','el','wr','ha','hi','kn','an','to']]
  def tube(mat,a,b,seq):m.tube(mat,[lerp(a,b,t) for t,r in seq],[r for t,r in seq],12)
  tube('mail',b,k,[(0,thigh+.28),(.56,thigh),(.94,shin+.1),(1.06,shin)])
  tube('plate',k,r,[(-.11,1.58),(.02,1.69),(.14,1.5),(.43,shin+.12),(.6,1.44)])
  tube('shoe',k,r,[(.34,boot+.12),(.44,boot+.12),(.49,boot-.15),(.8,1.5),(1.04,1.68)])
  foot=unit(o-r);right=unit(np.cross(foot,up if z[2]>.6 else z));vert=np.cross(right,foot)
  m.loft('shoe',[(r+foot*t+vert*v,vert*d,right*u) for t,v,u,d in [(-1.63,-.38,1.15,1.34),(0,-.24,1.71,1.67),(2,-.56,1.66,1.32),(5,-.96,1.48,.93),(9.26,-1.38,.22,.32)]],12)
  tube('mail',a,e,[(0,arm),(.45,arm+.11),(.86,arm-.38),(1,1.65)])
  tube('plate',a,e,[(-.19,1.2),(-.08,cap-.35),(.12,cap),(.32,cap-.04),(.38,cap-.25)])
  tube('plate',e,w,[(-.14,1.53),(0,1.89),(.26,1.56),(.61,1.25)])
  m.oval('plate',e+unit(e-(w+a)/2)*1.4,(x,y,z),(1.3,1.3,1.32),8,3)
  tube('hand',e,w,[(.52,1.72),(.63,1.66),(1,1.19)])
  tube('hand',w,f,[(-.12,1.16),(.48,hand-.12),(.97,hand-.22),(1.29,.75)])
 # One continuous mass of hair, swept down the back of the neck.
 hd=J['head'];front=unit(y-z*.17) if z[2]<.73 else unit(lerp(y,A(0,1,0),.58)-up*.18);front=unit(J.get("face",front));right=unit(np.cross(front,z));vert=np.cross(right,front)
 at=lambda u,v,t:hd+right*u+front*v+vert*t
 def head(mat,rs):m.loft(mat,[(at(0,v,t),right*w,front*d) for t,v,w,d in rs],16)
 head('hair',[(-10,-4,1.5,1.25),(-6,-3,2.26,1.93),(-2,-1.9,2.65,2.4),(.8,-.8,2.87,3.18),(2.6,-.51,2.37,2.85),(3.8,-.58,1.13,1.47)])
 for q in [-1,1]:
  for l in range(3):
   pts=[at(q*u,v,t) for u,v,t in [(.22,-.2+1.1*l,3.6),(1.76,.1+1.1*l,2.6),(2.65,-1.58+1.32*l,.54),(2.55,-2.45+1.12*l,-2.9),(1.86,-3.7+.65*l,-6.4),(1.12,-4+.5*l,-9.9)]]
   m.tube('hair',pts,[.35,.65,.61,.64,.5,.19],6,up=front)
   m.tube('lock',[p+q*right*.47 for p in pts[1:-1]],[.21,.29,.29,.15],5,up=front)
  m.tube('lock',[at(q*u,v,t) for u,v,t in [(.25,-1.7,3.6),(1,-3.31,1),(1.28,-4.1,-2),(1,-4.86,-6),(.54,-5.11,-9.6)]],[.07,.22,.27,.26,.08],6,up=right)
 m.line=.17
 head('skin',[(-4,1.65,1.08,1.26),(-2.82,1.25,1.94,2.13),(-.7,1.15,2.33,2.54),(1.34,1,2.2,2.32)])
 head('skin',[(-1.95,3.31,.56,.47),(-1.38,3.88,.45,.56),(.25,3.44,.34,.3)])
 for q in (-1,1):
  m.tube('eye',[at(q*.37,3.66,-.31),at(q*1.68,3.12,.12)],[.22,.29],6,up=vert)
 m.oval('lip',at(0,3.32,-2.67),(right,front,vert),(.79,.18,.17),8,3)
 m.line=.28
 a,b=J['scA'],J['scB'];d=unit(b-a);u=unit(np.cross(px,d));v=np.cross(d,u)
 m.loft('scab',[(lerp(a,b,t),u*w,v*r) for t,w,r in [(0,1.09,.68),(.62,.96,.58),(.94,.88,.52),(1,.46,.37)]],8)
 tube('brass',a,b,[(0,1.13),(.045,1.1)]);tube('brass',a,b,[(.95,.78),(1,.53)])
 if J.get('swF',A(0))[0]>.5:
  grip=J['haR'];blade=unit(J['swT']-grip)
  axis=unit(np.cross(blade,x if abs(blade@x)<.85 else y));side=np.cross(blade,axis)
  guard=grip+blade*2.25
  m.tube('belt',[grip-blade*3,guard],[.48,.56],8)
  m.oval('brass',grip-blade*3,(axis,side,blade),(.84,.84,.84),6,3)
  m.tube('brass',[guard-axis*3.65,guard+axis*3.65],[.4,.4],8)
  m.loft('blade',[(grip+blade*t,axis*w,side*r) for t,w,r in [(2.3,1.05,.72),(20,.9,.62),(24,.66,.44),(26,.05,.05)]],4)
 else:
  m.tube('belt',[a,a-4*d],[.63,.55],8);m.tube('brass',[a-2.6*u,a+2.6*u],[.42,.42],8)
 return m
figure=build
