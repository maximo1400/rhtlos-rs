"""add_cloak(m,J): the disguise of the town, a long brown hooded cloak with a green lining.
Joints: clF = (1, 0, 0) closed all round | (2, r, l) open in front, by these angles to the right and to the left | (3, r, l) the same with the hood thrown back |
(4, height, open) sliding down behind him | (5, 0, 0) a heap behind his heels; clG the ground under its middle. Materials: cloak, lining (bake.py). Under the closed cloak only the face and the boots are drawn."""
from math import sin,cos,pi
import numpy as np
from model import lerp,unit,crease,smooth,straight
SEEN={'skin','eye','white','hair','lip','toe','sole','shaft','cuff'}
def square(a,n=2.6): return (abs(cos(a))**n+abs(sin(a))**n)**(-1/n)
def add_cloak(m,J):
    if 'clF' not in J or J['clF'][0]<.5: return
    if J['clF'][0]>1.5: return open_cloak(m,J)
    keep=[i for i,n in enumerate(m.m) if n in SEEN];m.f=[m.f[i] for i in keep];m.m=[m.m[i] for i in keep]
    # in the shadow of the hood: only the chin catches the light
    hz=J['head'][2]
    for i,f in enumerate(m.f):
        c=np.mean([m.v[j] for j in f],0)
        if c[2]>hz+1.6 and m.m[i] in('skin','eye','white','hair','lip'): m.m[i]='hollow'
    up=np.array([0,0,1.]);G=J['clG'];x=J['shR']-J['shL']+J['hiR']-J['hiL'];x=unit(x-up*x.dot(up));y=np.cross(up,x);at=lambda i,j,k:G+x*i+y*j+up*k;old=m.line
    R=[(0,11.9,9.3,.7),(1.1,11.6,9.0,.7),(2.6,11.0,8.5,.8),(10,11.1,8.4,.9),(20,11.3,8.0,1.),(30,10.7,7.5,1.),(38,10.4,6.8,.9),(42.5,10.2,6.0,.6),(45.5,9.7,5.4,.4),(47.3,7.2,5.,.6),(48.4,4.6,4.4,1.)]
    R=[R[0]]+[tuple(np.interp(z,[r[0] for r in R],[r[c] for r in R]) if c else z for c in range(4)) for z in np.linspace(1.1,48.4,44)]
    ts=[r[0]/48.4 for r in R];n0=len(m.v);front=pi/2+.17;da=lambda a:abs((a-front+pi)%(2*pi)-pi)
    slit=lambda t,a:max(0,1-da(a)/.16)*(1-smooth(.45,.95,t))
    rib=lambda t,a:(crease(5.5*a+.8+.5*sin(t*5))+.7*crease(3.5*a+2.1-t))*(1-smooth(.55,.9,t))
    # folds sagging over the back, from shoulder to shoulder
    drape=lambda t,a:.5*crease(t*19-1.9*(1-max(0,-sin(a))**2))*max(0,-sin(a))**.7*smooth(.48,.62,t)*(1-smooth(.86,.93,t))
    sh=lambda i,a:square(a)*(1-.035*rib(ts[i],a)-.10*slit(ts[i],a)-.035*drape(ts[i],a))
    m.line=.5;m.loft('cloak',[(at(0,c,z),x*w,y*d) for z,w,d,c in R],72,shape=sh,dark=lambda i,a:-.62*(1-smooth(0,.07,i))+.2*slit(i,a)+.22*rib(i,a)+.12*smooth(.1,.3,i)+drape(i,a))
    # The hem lifts beside the slit and lets the forward foot out
    for i in range(6):
        for j in range(72):
            a=2*pi*j/72;m.v[n0+i*72+j]=m.v[n0+i*72+j]+up*(7.-1.*i)*max(0,1-da(a)/.42)
    # Hood: drawn from between the shoulders up over the head to its rim before the face
    H=[(-6.2,45.6,.6,.6),(-5.2,46.9,3.,2.4),(-2.6,48.8,5.,4.6),(.8,49.9,5.9,5.7),(4.,50.3,5.7,5.6),(6.5,49.9,5.2,5.0),(7.9,49.5,4.6,4.4)]
    P=[at(0,j,k) for j,k,_,_ in H];D=[unit(P[min(i+1,6)]-P[max(i-1,0)]) for i in range(7)];hr=[(p,x*w,np.cross(x,d)*h) for p,d,(_,_,w,h) in zip(P,D,H)]
    m.loft('cloak',hr,36,closed=False,shape=lambda i,a:square(a,2.2)*(1-.03*crease(i*1.1+.6*cos(a))),dark=lambda t,a:-.3*smooth(.86,1,t)+.18*crease(t*7+.6*cos(a)))
    m.line=0;inner=[(p-d*.05,u*.93,v*.93) for (p,u,v),d in zip(hr[2:],D[2:])][::-1];m.loft('hollow',inner,36,closed=False,dark=lambda t,a:.5+.5*t)
    m.line=0;m.oval('skin',at(0,7.1,48.0),(x,y,up),(1.25,.7,1.5),10,6)
    m.line=.45;m.loft('cloak',[(at(0,.6,z),x*w,y*d) for z,w,d in ((45.2,7.6,5.2),(46.2,7.2,5.5),(47.,5.6,5.0))],36,shape=lambda i,a:square(a),dark=lambda t,a:.35)
    m.line=old

PROF=[(0,11.9,9.3),(1.1,11.6,9.0),(2.6,11.0,8.5),(10,11.1,8.4),(20,11.3,8.0),(30,10.7,7.5),(38,10.4,6.8),(42.5,10.2,6.0),(45.5,9.0,5.4),(47.3,6.6,5.),(48.4,4.6,4.4)]
def shell(m,rings,half=.3):
    """rings: (outer points, inner points), each from his left edge round the back to his right edge; brown outside, green inside."""
    n=len(rings[0][0]);n0=len(m.v);m.k+=1;o=m.k*17.3;k=2*n
    for i,(A,B,da) in enumerate(rings):
        far=0;C=np.mean(A,0)
        for j,p in enumerate(list(A)+list(B)[::-1]):
            q=A[j] if j<n else B[2*n-1-j];t=j if j<n else 2*n-1-j;d=p-C;m.v.append(p);m.t.append((o+d[0],d[1],p[2]+i*.01));m.d.append(da[t] if j<n else .25);m.w.append(m.line)
    for i in range(1,len(rings)):
        b=n0+i*k
        for j in range(k):
            l,r=b+j,b+(j+1)%k;m.f.append((l-k,r-k,r,l));m.m.append('cloak' if j<n-1 or j in(n-1,k-1) else 'lining')
    for b,rev in ((n0,1),(n0+(len(rings)-1)*k,0)):
        for j in range(n-1):
            q=(b+j,b+j+1,b+k-2-j,b+k-1-j);m.f.append(q[::-1] if rev else q);m.m.append('cloak')
HIDE={'string','quiver','fletch','plume','scabbard','hat','brim','band','feather','bow','bowstring','guard'}
def open_cloak(m,J):
    kind,pr,pl=J['clF'];up=np.array([0,0,1.]);G=J['clG']*np.array([1,1,0]);x=J['hiR']-J['hiL'];x=unit(x-up*x.dot(up));y=np.cross(up,x);old=m.line;hd=J['head']
    if kind<2.5:
        keep=[i for i,n in enumerate(m.m) if n not in HIDE];m.f=[m.f[i] for i in keep];m.m=[m.m[i] for i in keep]
        for i,f in enumerate(m.f):
            if m.m[i] in('skin','eye','white','hair','lip') and np.mean([m.v[j] for j in f],0)[2]>hd[2]+1.6 and abs(np.mean([m.v[j] for j in f],0)-hd).max()<7: m.m[i]='hollow'
    n=61;U=np.linspace(0,1,n)
    if kind<3.5:   # hanging from the shoulders: over the hips and, higher up, wherever shoulders and elbows push it
        hip=(J['hiL']+J['hiR'])/2;sh=(J['shL']+J['shR'])/2;nk=J['neck'];top=nk[2]+3.4;K=top/48.4
        Zk=[0,hip[2],sh[2],top];Cx=[G,hip+y*-.4,sh+y*-.6,nk+(nk-sh)*.2]
        S=[(J['shL'],3.6),(J['shR'],3.6),((J['shL']+J['elL'])/2,2.9),((J['shR']+J['elR'])/2,2.9),(J['elR'],2.7),(J['elL'],2.7),(hip,6.),((hip+sh)/2-y*1.2,5.2),(sh-y*1.8,5.2)]
        S=[(q,rr) for i,(q,rr) in enumerate(S) if i not in(2,3,4,5) or kind<2.5 and (q-sh).dot(y)<1.5]   # an arm reaching forward comes out of the opening
        rings=[]
        for z in np.concatenate([[0,1.1],np.linspace(2.6,48.4,44)]):
            w,d=(np.interp(z,[p[0] for p in PROF],[p[c] for p in PROF]) for c in (1,2));h=z*K;c=np.array([np.interp(h,Zk,[q[i] for q in Cx]) for i in range(2)]+[h]);f=1-smooth(38,45.5,z);fa=min(1,f+.0)
            ol,or_=(max(.03,v*fa) for v in (pl,pr));a=pi/2+ol+U*(2*pi-ol-or_);rad=np.array([1/((abs(cos(t)/w))**2.5+(abs(sin(t)/d))**2.5)**.4 for t in a]);need=np.zeros(n)
            for q,rr in S:
                dz=(h-q[2]);dn=abs(dz)/(24. if dz<0 and rr<2.8 else 12. if dz<0 else 4.)   # cloth hangs down from what pushes it
                if dn>=1: continue
                v=q-c;v=np.array([v.dot(x),v.dot(y)]);g=(1-dn*dn)**.5
                for j,t in enumerate(a):
                    e=np.array([cos(t),sin(t)]);al=v@e;off=abs(v[0]*e[1]-v[1]*e[0]);R_=rr+.6
                    if al>0 and off<R_: need[j]=max(need[j],(al+(R_*R_-off*off)**.5)*g)
            R0=np.maximum(rad*(1 if z>5 or kind<2.5 else 1),need*(1 if z>8 else 0));
            for _ in range(3): R0=np.maximum(R0,np.convolve(np.pad(R0,2,mode='edge'),[.1,.22,.36,.22,.1],'valid'))
            rib=np.array([(crease(5.5*t+.8+.5*sin(z*.1))+.7*crease(3.5*t+2.1-z*.02))*(1-smooth(28,44,z)) for t in a]);b=np.maximum(0,-np.sin(a));dr=.5*np.array([crease(z*.39-1.9*(1-q*q)) for q in b])*b**.7*smooth(23,30,z)*(1-smooth(42,45,z))
            R0=R0*(1-.035*rib-.035*dr);P=[c+x*cos(t)*q+y*sin(t)*q for t,q in zip(a,R0)];I=[c+x*cos(t)*(q-.55)+y*sin(t)*(q-.55) for t,q in zip(a,R0)]
            rings.append((P,I,-.62*(1-smooth(0,3.2,z))+.22*rib+.12*smooth(5,14,z)+dr))
        # the hem lifts at the front edges, the forward foot comes out
        for i in range(5):
            for q in rings[i][:2]:
                for j in range(n): q[j]=q[j]+up*(3.-.7*i)*max(0,1-min(j,n-1-j)/5)
        m.line=.5;shell(m,rings)
        o=hd-np.array([0,0,50.])
        if kind<2.5:
            f=J['hatf']-hd;f=unit(f*np.array([1,1,0])+1e-6);hx=np.cross(f,up);o=hd-f*1.6;H=[(-6.2,-4.6,.6,.6),(-5.2,-3.3,3.,2.4),(-2.6,-1.4,5.,4.6),(.8,-.3,5.9,5.7),(4.,.1,5.7,5.6),(6.5,-.3,5.2,5.0),(7.9,-.7,4.6,4.4)];nb=(nk-y*2.6)
            P=[o+f*j+up*k for j,k,_,_ in H];P[0]=lerp(P[0],nb-y*2.4+up*2.,.7);P[1]=lerp(P[1],nb-y*1.6+up*2.6,.4);D=[unit(P[min(i+1,6)]-P[max(i-1,0)]) for i in range(7)];hr=[(p,hx*w,np.cross(hx,d)*h) for p,d,(_,_,w,h) in zip(P,D,H)]
            m.line=.5;m.loft('cloak',hr,36,closed=False,shape=lambda i,a:square(a,2.2)*(1-.03*crease(i*1.1+.6*cos(a))),dark=lambda t,a:-.3*smooth(.86,1,t)+.18*crease(t*7+.6*cos(a)))
            m.line=0;m.oval('skin',o+f*7.0+up*-2.1,(hx,f,up),(1.25,.7,1.5),10,6);inner=[(p-d*.05,u*.93,v*.93) for (p,u,v),d in zip(hr[2:],D[2:])][::-1];m.loft('hollow',inner,36,closed=False,dark=lambda t,a:.5+.5*t)
        else:   # thrown back: a roll behind the neck
            m.line=.45;c=nk-y*3.4+up*1.2;m.oval('cloak',c,(x,unit(y+up*.35),unit(up-y*.35)),(6.6,3.9,3.6),24,10)
    elif kind<4.5:   # let go, the cloth still stands behind him
        hgt=pr;rings=[]
        for t in np.linspace(0,1,34):
            z=t*hgt;w=np.interp(t,[0,.03,.1,.5,.8,.93,1],[11.9,11.2,10.2,9.6,8.6,6.2,2.2]);d=np.interp(t,[0,.03,.1,.5,.8,.93,1],[8.6,8.,7.4,7.,6.4,4.6,1.6]);c=G-y*(2.6+7.*t**1.2)+up*z;a=pi/2+pl*(1-.5*smooth(.8,1,t))+U*(2*pi-2*pl*(1-.5*smooth(.8,1,t)))
            R0=np.array([1/((abs(cos(q)/w))**2.4+(abs(sin(q)/d))**2.4)**(1/2.4) for q in a]);b=np.maximum(0,-np.sin(a));dr=.5*np.array([crease(z*.42-1.9*(1-q*q)) for q in b])*b**.7*smooth(.45,.65,t);rib=np.array([(crease(5.5*q+.8+.5*sin(z*.1))+.7*crease(3.5*q+2.1)) for q in a])*(1-smooth(.5,.85,t))
            R0=R0*(1-.045*rib-.05*dr);rings.append(([c+x*cos(q)*e+y*sin(q)*e for q,e in zip(a,R0)],[c+x*cos(q)*(e-.55)+y*sin(q)*(e-.55) for q,e in zip(a,R0)],-.62*(1-smooth(0,.08,t))+.22*rib+.1*smooth(.1,.3,t)+dr))
        m.line=.5;shell(m,rings)
    else:
        m.line=.5;C=lambda z,b:G-y*b+up*z
        m.loft('cloak',[(C(z,b),x*w,y*d) for z,w,d,b in ((0,10.6,6.6,7.5),(.8,10.4,6.4,7.5),(2.2,8.9,5.3,7.4),(3.4,8.2,4.7,7.4),(4.6,8.,4.6,7.6))],48,shape=lambda i,a:square(a,2.3)*(1-.05*crease(4.5*a+i*.6)),dark=lambda t,a:.3*crease(4.5*a+t*2)-.35*(1-smooth(0,.3,t)))
        m.loft('cloak',[(C(z,b),x*w,y*d) for z,w,d,b in ((4.,7.,4.4,8.),(5.2,8.6,5.2,8.),(7.,9.1,5.5,8.1),(9.4,8.7,5.1,8.3),(11.4,7.,4.,8.5),(12.7,4.2,2.4,8.6),(13.1,1.,.6,8.6))],48,shape=lambda i,a:square(a,2.3)*(1-.04*crease(3.5*a+i*.5+1)),dark=lambda t,a:.45*(1-smooth(0,.3,t))+.35*crease(t*9+1.2*cos(a)))
        m.loft('lining',[(C(1.2+z,b),x*w+up*0,y*d) for z,w,d,b in ((0,4.,1.6,1.6),(3,3.6,1.6,2.2),(6,2.4,1.2,3.))],16)
    m.line=old
