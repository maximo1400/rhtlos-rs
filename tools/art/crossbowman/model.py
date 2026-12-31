from math import cos,sin,pi,tau,radians
import numpy as np
A=lambda *v:np.array(v,float)
def unit(v): return v/max(np.linalg.norm(v),1e-9)
def lerp(a,b,t): return a+(b-a)*t
# Flat faces round a part. A face, not a corner, looks to the side and to the front.
FACES={'mail':6,'hood':6,'plate':6,'helm':8,'tab':8,'stripe':8,'hem':8,'belt':8,'garter':6,'shoe':6,'sole':4,'hand':4,'scab':4,'grip':4,'guard':4}
def flat(n,a): return 1.03*(pi/n/sin(pi/n)*cos(pi/n))**.0*(1+.35/n)*cos(pi/n)**.6/cos((a+pi/n)%(tau/n)-pi/n)
class Mesh:
    def __init__(s): s.v=[];s.f=[];s.m=[];s.t=[];s.d=[];s.w=[];s.uv={};s.k=0;s.line=.45   # d: painted shade, 0..1; w: width of the dark outline; line: the width in use
    def loft(s,mat,rings,sides=20,closed=True,shape=None,dark=None,length=None,base=None):
        n0=len(s.v);s.k+=1;far=0;o=s.k*17.3;F=FACES.get(base or ('tab' if callable(mat) else mat))
        if F: sides=2*F*max(1,round(sides/(2*F)))
        for i,(p,x,y) in enumerate(rings):
            rr=max(np.linalg.norm(x),np.linalg.norm(y));far+=np.linalg.norm(p-rings[i-1][0]) if i else 0
            for j in range(sides):
                a=tau*j/sides;k=(shape(i,a) if shape else 1)*(flat(F,a) if F else 1)
                if getattr(s,'chain',False):s.uv[len(s.v)]=(a*24/tau,i)
                s.v.append(p+x*cos(a)*k+y*sin(a)*k);s.t.append((o+rr*cos(a),rr*sin(a),far if length is None else length*i/(len(rings)-1)));s.d.append(dark(i/(len(rings)-1),a) if dark else 0.);s.w.append(s.line)
                if i: b=n0+i*sides;l,r=b+j,b+(j+1)%sides;s.f.append((l-sides,r-sides,r,l));s.m.append(mat(i-1,(j+.5)/sides*tau) if callable(mat) else mat)
        if closed:
            for r0,rev in ((n0,1),(n0+(len(rings)-1)*sides,0)):
                c=len(s.v);s.v.append(np.mean(s.v[r0:r0+sides],0));s.t.append(tuple(np.mean(s.t[r0:r0+sides],0)));s.d.append(s.d[r0]);s.w.append(s.line)
                for j in range(sides):
                    q=(r0+j,r0+(j+1)%sides,c);s.f.append(q[::-1] if rev else q);s.m.append((mat(0 if rev else len(rings)-2,0.) if callable(mat) else mat))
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
def joints(z,job): return {str(n):p.astype(float) for n,p in zip(z['names'],z[job]) if np.isfinite(p).all()}
def figure(J, mesh_type=Mesh):
    m=mesh_type();m.line=.32;m.at={}
    Z=A(0,0,1);hip=(J['hiL']+J['hiR'])/2;sh=(J['shL']+J['shR'])/2
    z=unit(sh-hip);y=unit(np.cross(z,J['shR']-J['shL']));x=np.cross(y,z)
    m.ref=(-z,x)
    def at(u,v,w):return sh+x*u+y*v+z*w
    for side in 'LR':
        a,e,w,h,l,k,b,t=[J[i+side] for i in ('sh','el','wr','ha','hi','kn','an','to')]
        m.at['legs'+side]=len(m.v)
        m.tube('leg',[lerp(l,k,.45),k,lerp(k,b,.4),lerp(k,b,.66),lerp(k,b,.8)],[2.1,2.26,2.14,1.86,1.6],10)
        m.tube('shoe',[lerp(k,b,.68),lerp(k,b,.8),b],[1.95,1.85,1.6],10)
        foot=unit(t-b);sideaxis=unit(np.cross(foot,Z if z[2]>.72 else z));u=np.cross(sideaxis,foot)
        m.loft('shoe',[(b+foot*d+u*h_, -sideaxis*r,u*hh) for d,h_,r,hh in [(-1.7,.8,1.22,1.35),(0,1,1.67,1.63),(2,.73,1.76,1.35),(5.35,.32,1.12,.78),(6.85,.4,.14,.23)]],8)
        m.oval('plate',k+y*.56-Z*.85,(x,y,z),(2.84,2.67,2.78),10,5)
        m.at['up'+side]=len(m.v)
        m.tube('mail',[a,lerp(a,e,.45),e],[2.05,2.1,1.9],10)
        m.oval('mail',e,(x,y,z),(1.92,1.92,1.92),8,4)
        m.at['lo'+side]=len(m.v)
        m.tube('mail',[e,lerp(e,w,.23),lerp(e,w,.5),w],[1.88,2.1,1.95,1.5],10)
        m.at['ha'+side]=len(m.v)
        m.tube('hand',[w,lerp(w,h,.52),h],[1.08,1.39,1.1],8)
    m.at["rest"]=len(m.v)
    def coat(mat,rows):
        m.loft(mat,[(at(0,0,h),x*w*.735,y*d*.75) for h,w,d in rows],32,dark=lambda t,a:.69*abs(cos(a))**4+.39*abs(cos(6*a+.36))**6 if mat=="tab" else 0)
    H=np.linalg.norm(sh-hip)
    m.chain=True
    coat('hauberk',[(-H-1,7.21,5.4),(-9,6.9,5.3),(-4,7.76,5.7),(0,7.4,4.35),(1,4,3)])
    m.chain=False
    # Let the hem follow the moving thighs without leaning with the chest.
    down=unit((J["knL"]+J["knR"]) * .5-hip) if z[2]<.72 else -Z
    sy=unit(np.cross(-down,x))
    def skirt(i):
        t=i/6
        p=hip-down*(-7.7+i*1.35)
        knees=[J['kn'+s] for s in 'LR']
        swing=max(abs((k-hip)@y) for k in knees)
        return p+sy*(1-t),x*.95*(8.22-.26*i),sy*.92*(6.62-.22*i+.18*swing*(1-t))
    m.chain=True
    m.loft('chain',
           [skirt(i) for i in range(7)],48,base="tab",closed=False,dark=lambda t,a:.27*abs(cos(a))**3)
    m.chain=False
    m.loft('trim',[skirt(-.75),skirt(.08)],32,base="tab",closed=False)
    p0,x0,y0=skirt(-.74)
    m.loft("lining",[(p0,x0,y0),(p0-down*1.2,x0*.88,y0*.88)],32,base="tab")
    coat('belt',[(-11.9,7.83,6.1),(-10.2,7.65,5.89)])
    m.loft('belt',[(at(-5.9,-1.9,h),x*r,y*d) for h,r,d in [(-17,.92,1.1),(-15,1.43,1.64),(-10.9,1.25,1.33)]],10)
    m.oval('brass',at(0,4.49,-11),(x,y,z),(1,.34,.73),6,4)
    # The helmet clears the cape even when the spine is almost horizontal.
    lean=max(0,min(1,(.87-z[2])/.68))
    c=J['head'].copy()
    if z[2]>-.3:
        c+=lean*(Z*.5+.6*y)
        c+=z*max(0,(5.4-2.2*lean)-(c-sh)@z)
        c+=Z*max(0,.8-(c-sh)@Z)

    c-=.52*z
    start=len(m.v)
    rings=[(sh+z*h,x*r,y*d) for h,r,d in [(-3.1,9.35,5.6),(-2.1,9.55,5.7),(-.9,9.35,5.45),(.4,8.3,5.0),(1.45,6.3,4.45),(2.3,4.6,3.9),(3.05,3.3,3.3),(3.5,1.6,1.6)]]
    m.loft('mantle',rings,32,closed=False,shape=lambda i,a:1+.035*(1-i/6)*sin(5*a+.7)+.02*(1-i/6)*sin(9*a),dark=lambda t,a:.12*abs(cos(a))**3+.1*(1-t))
    for i in range(7*32):
        a=tau*(i%32)/32
        m.v[start+i]-=z*((1.5*sin(a)**2+.35*sin(5*a+.7))*(1-i//32/6))
    m.loft('gap',[(sh-z*2.2,x*6.6,y*4.2),(sh-z*.6,x*6.2,y*3.7)],20,closed=False)
    f=unit(J.get('face',y+z*.23))
    if z[2]>-.3:
        f=unit(f+lean*Z*.2)
        for i in range(start,len(m.v)):
            d=m.v[i]-c
            if d@d<9.6: m.v[i]=c+unit(d)*3.1-Z*.3
    right=unit(np.cross(f,Z if z[2]>-.3 and abs(f[2])<.97 else z));u=np.cross(right,f)
    m.at['head']=len(m.v)
    m.head_frame = c,right,f,u
    m.tube('hood',[sh+z,c-f-u*1.5],[2.45,2.15],12)
    def head(mat,rows):
        m.loft(mat,[(c+f*j+u*k,right*r,f*d) for j,k,r,d in rows],24 if mat=='helm' else 12)
    m.line=.22
    head('hood',[(-.62,-5,2.95,2.92),(-.73,1,2.82,2.83)])
    head('skin',[(1,-3.54,1.29,1.67),(.8,-2,2.28,2.47),(.65,.9,2.36,2.63)])
    head('skin',[(3,-1.57,.46,.41),(3.45,-1,.5,.68),(3,0,.3,.3)])
    for q in (-1,1):m.oval('eye',c+right*q+f*3-u*.34,(right,f,u),(.4,.29,.23),6,3)
    head('helm',[(-.1,-.1,3.05,3.4),(-.14,.56,3.12,3.42),(-.2,1.55,2.9,3.15),(-.26,2.5,2.35,2.55),(-.32,3.3,1.55,1.7),(-.36,3.85,.75,.85),(-.38,4.05,.18,.2)])
    head('brim',[(-.1,-.2,3.16,3.52),(-.12,.3,3.2,3.54)])
    m.at['gear']=len(m.v)
    # The two grips set the direction of a rigid stock.
    grip=(J['haR']+J['haL'])/2+Z*.52
    axis=unit(A(-.78,.65,-.13)+.024*(J['haL']-J['haR']-A(-8,7,-2))); across=unit(np.cross(axis,Z)); top=np.cross(across,axis)
    if 'state' in J:
        if not J['state'][2]:return m
        grip,axis,across=J['origin'],J['axis'],J['cross']
    else:across=unit(across-.19*top)
    top=unit(np.cross(across,axis))
    m.weapon_start=len(m.v)
    def gun(d,s=0,h=0):return grip+d*axis+s*across+h*top
    m.loft('wood',[(gun(d),-across*r,top*h) for d,r,h in [(-10.6,.78,1.3),(-6,.81,1),(7,.77,.91),(11,.83,.88)]],8)
    m.tube('brass',[gun(-5,0,.9),gun(9,0,.9)],.25,6)
    m.tube('plate',[gun(9.6),gun(11.3)],1.06,8)
    m.tube('steel',[gun(d,s) for d,s in [(11,-.85),(14,-1.97),(16,-1.38),(16,1.38),(14,1.97),(11,.85)]],.57,6)
    # Circular prod, 25-unit chord and 8.8-unit sagitta at rest.
    pull,bolt,shown=J.get('state',A(0,0,1))
    span=12.5-1.0*pull;depth=8.8+1.25*pull
    radius=(span*span+depth*depth)/(2*depth)
    ang=np.arcsin(span/radius)
    tips=[gun(9.6+radius*(cos(t)-1),span*sin(t)/sin(ang),.55) for t in np.linspace(-ang,ang,25)]
    m.tube('limb',tips,[.48+.25*sin(pi*i/24) for i in range(25)],6,up=top)
    m.tube('string',[tips[0],gun(9.6-depth-pull*6.5,0,.55),tips[-1]],.225,5)
    if bolt:
        m.tube('steel',[gun(-6,0,1.35),gun(10,0,1.35)],.28,6)
        m.tube('ridge',[gun(10,0,1.35),gun(12,0,1.35)],[.64,.04],6)
    return m
def build(J, mesh_type=Mesh):
    m=figure(J,mesh_type)
    # Surface coordinates wrap around the coat. Alternating rows offset by half a link.
    for face,t in zip(m.f,m.m):
        if t not in ('chain','hauberk'):continue
        for i in face:
            if i in m.uv:
                a,b=m.uv[i];m.t[i]=(a*1.15*2*18/24+.115*sin(a*4+b),.25*cos(a*.9+b*.43),b*1.35*1.15/1.5 if t=='chain' else [0.,3.15,6.55,9.3,10.1][int(b)])
    return m
