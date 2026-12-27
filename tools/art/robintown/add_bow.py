"""add_bow(m,J): the bow in his hand, its string and the arrow. Call after build(J) when the joints below exist.
Joints: bowF = (1 bow in the hand | 0 on the back, 1 arrow shown | 0, 1 string held | 0); bowG grip, bowU upper tip, bowD lower tip, bowK where the string is held (middle of the string when at rest); arrN nock and arrT tip of the arrow.
Materials: bowhand and bowstring (new, colours in bake.py's C), strap, staff (arrow shaft), fletch, belt (arrow head)."""
from math import sin,cos,pi,tau,atan2
import numpy as np
from model import lerp,unit
def limb(G,tip,u,v,n=9):
    """An arc leaving the grip along u and bending towards v, to the tip."""
    d=tip-G;x,y=d.dot(u),d.dot(v);th=2*atan2(y,x)
    if abs(th)<.02: return [lerp(G,tip,i/n) for i in range(n+1)]
    r=x/sin(th) if abs(sin(th))>.3 else y/(1-cos(th));return [G+u*r*sin(th*i/n)+v*r*(1-cos(th*i/n)) for i in range(n+1)]
def add_bow(m,J):
    if 'bowF' not in J or J['bowF'][0]<.5: return
    old=m.line,m.ref;G,U,D,K=(J['bow'+c] for c in 'GUDK');u=unit(U-D);v=(U+D)/2-G;v=unit(v-u*v.dot(u));m.ref=(u,v)
    b=limb(G,D,-u,v)[::-1][:-1]+limb(G,U,u,v);n=len(b)
    m.line=.3;m.tube('bowhand',b,[.36+.34*sin(pi*i/(n-1))**.7 for i in range(n)],8)
    m.tube('strap',[lerp(G,b[n//2-1],.75),G,lerp(G,b[n//2+1],.75)],[.85,.92,.85],8)
    m.line=.08;m.tube('bowstring',[U,K],[.27,.27],6);m.tube('bowstring',[D,K],[.27,.27],6)
    if J['bowF'][1]>.5:
        a,t=J['arrN'],J['arrT'];d=unit(t-a);x=unit(np.cross(d,u));y=np.cross(d,x);L=np.linalg.norm(t-a);m.ref=(d,x)
        m.line=.22;m.tube('staff',[a,t-d*1.5],[.36,.36],6)
        m.tube('belt',[t-d*2.2,t-d*1.9,t],[.3,.72,.05],6)
        m.line=.15
        for k in range(3):
            w=x*cos(k*tau/3)+y*sin(k*tau/3);m.tube('fletch',[a+d*.6,a+d*1.2+w*.5,a+d*4+w*.55,a+d*5.4],[(.12,.4),(.12,.65),(.12,.55),(.1,.2)],6,up=np.cross(w,d))
    m.line,m.ref=old
def add_purse(m,J):
    """The purse he throws (124) or gives (125). purF = (1 shown | 0), purP its middle. Materials: strap, leather."""
    if 'purF' not in J or J['purF'][0]<.5: return
    old=m.line;m.line=.3;p=J['purP'];up=np.array([0,0,1.]);x=np.array([1.,0,0]);y=np.array([0,1.,0])
    m.loft('strap',[(p+up*z,x*r,y*r) for z,r in ((-1.7,.5),(-1.3,1.25),(-.4,1.55),(.5,1.2),(1.1,.5),(1.7,.85))],12);m.line=old
