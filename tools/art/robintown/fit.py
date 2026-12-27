"""Fit a skeleton with coloured blobs to the 16 views of Robin's frames."""
import sys,time
sys.path[:0]=['tools',str(__import__('pathlib').Path(__file__).parent)]
import numpy as np,torch
from PIL import Image
import look
torch.set_num_threads(3)
J={}
def j(n,x,y,z): J[n]=(x,y,z)
j('pelvis',0,0,30);j('chest',0,0,40);j('neck',0,1,46.5);j('head',0,2.5,50)
for s,q in (('L',-1),('R',1)):
    j('sh'+s,q*6.5,0,44);j('el'+s,q*10,-1.5,36);j('wr'+s,q*12,2,29.5);j('ha'+s,q*12.3,4.5,27)
    j('hi'+s,q*3.2,0,28);j('kn'+s,q*4,2,17);j('an'+s,q*4.5,0,3);j('to'+s,q*5.5,6,1)
j('hatf',0,10,52);j('hatt',0,0,55.5);j('hatb',0,-4,51.5);j('fe0',3,2,54);j('fe1',4,-5,59)
j('bow0',14,-6,16);j('bow1',0,-9,40);j('bow2',-14,-6,63);j('qu0',-3,-7,33);j('qu1',4,-7,47);j('qu2',7,-7,53)
N=list(J);I={n:i for i,n in enumerate(N)}
LIME,DARK,MID,BOOT,BRAC,SKIN,HAIR,HAT,RED,WOOD,QUIV,FLET=[np.array(c)/255. for c in ((130,185,35),(32,62,30),(40,125,65),(105,62,20),(50,30,20),(225,175,130),(30,22,20),(75,85,40),(225,25,20),(165,125,80),(85,60,35),(200,150,110))]
B=[] # joints with weights, radius, colour
def chain(a,b,n,r0,r1,c0,c1=None,t0=0,t1=1):
    for k in range(n):
        t=t0+(t1-t0)*k/max(n-1,1);u=k/max(n-1,1);B.append(({a:1-t,b:t},r0+(r1-r0)*u,c0 if c1 is None or u<.5 else c1))
for s in 'LR':
    chain('hi'+s,'kn'+s,5,3.4,2.6,LIME);chain('kn'+s,'an'+s,3,2.5,2.2,LIME,None,.2,.55);chain('kn'+s,'an'+s,3,2.3,2.,BOOT,None,.68,1);chain('an'+s,'to'+s,3,1.9,1.5,BOOT)
    chain('sh'+s,'el'+s,2,2.9,2.7,DARK,None,0,.35);chain('sh'+s,'el'+s,2,2.4,2.2,LIME,None,.6,1);chain('el'+s,'wr'+s,2,2.1,2.,LIME,None,.2,.45);chain('el'+s,'wr'+s,2,2.,1.8,BRAC,None,.7,1);B.append(({'ha'+s:1},1.7,SKIN))
    chain('sh'+s,'chest',3,3.6,4.6,DARK,None,.1,.8)
    chain('hi'+s,'pelvis',2,4.6,4.8,MID,None,0,.6)
    B.append(({'hi'+s:.75,'kn'+s:.25},4.4,MID))
chain('pelvis','chest',5,5.,5.2,MID,DARK);chain('chest','neck',3,5.,3.,DARK)
B+= [({'head':1},3.1,SKIN),({'head':.8,'hatb':.2},3.1,HAIR),({'head':.6,'neck':.4},2.6,HAIR)]
chain('hatb','hatf',5,2.,.9,HAT);chain('head','hatt',3,3.,1.8,HAT,None,.4,1);chain('fe0','fe1',4,.7,.6,RED)
for k in range(17):
    t=k/16;B.append(({'bow0':(1-t)**2,'bow1':2*t*(1-t),'bow2':t*t},.75,WOOD))
chain('qu0','qu1',5,1.7,2.1,QUIV);chain('qu1','qu2',2,1.6,1.6,FLET)
W=torch.zeros(len(B),len(N));
for i,(w,_,_) in enumerate(B):
    for n,v in w.items(): W[i,I[n]]=v
rad0=torch.tensor([b[1] for b in B]).float();col0=torch.tensor(np.array([b[2] for b in B])).float()
BONES=[(a+s,b+s) for s in 'LR' for a,b in (('sh','el'),('el','wr'),('wr','ha'),('hi','kn'),('kn','an'),('an','to'))]+[('pelvis','chest'),('chest','neck'),('neck','head')]+[(('chest'),'sh'+s) for s in 'LR']+[('pelvis','hi'+s) for s in 'LR']+[('head',h) for h in ('hatf','hatt','hatb','fe0','fe1')]+[('fe0','fe1'),('hatf','hatb'),('neck','hatf'),('neck','hatb')]+[('chest',h) for h in ('bow0','bow1','bow2','qu0','qu1','qu2')]+[('bow0','bow2'),('bow0','bow1'),('qu0','qu1'),('bow0','pelvis'),('bow2','neck'),('qu0','pelvis'),('hiL','hiR'),('shL','shR')]
BA=torch.tensor([[I[a],I[b]] for a,b in BONES])
X0,X1,Y0,Y1=10,100,4,104
px=torch.stack(torch.meshgrid(torch.arange(X0,X1)+.5-55,torch.arange(Y0,Y1)+.5-85,indexing='xy'),-1).float()
BG=torch.tensor([.62,.1,.62])
def load(anim,k):
    V=np.stack([look.cell(look.byid[anim][d]['frames'][k])[0] for d in range(16)])[:,Y0:Y1,X0:X1]
    m=torch.tensor(V[...,3]==255).float();return torch.tensor(V[...,:3]/255.).float()*m[...,None]+BG*(1-m[...,None]),m
def render(P,rad,col,cam,dirs=range(16),tau=.45,gam=1.2,pick=None):
    C=W@P;out=[];ms=[]
    s,c=torch.sin(cam[0]),torch.cos(cam[0]);q=px.reshape(-1,2)
    for k,d in enumerate(dirs):
        t=d*np.pi/8;x=C[:,0]*np.cos(t)+C[:,1]*np.sin(t);y=-C[:,0]*np.sin(t)+C[:,1]*np.cos(t)
        X=x+cam[1];Y=-(y*s+C[:,2]*c)+cam[2];Zn=-y*c+C[:,2]*s;p=q if pick is None else q[pick[k]]
        D2=(p[None,:,0]-X[:,None])**2+(p[None,:,1]-Y[:,None])**2+1e-4;D=D2.sqrt()
        a=torch.sigmoid((rad[:,None]-D)/tau)
        h=(rad[:,None]**2-D2).clamp(min=0).add(1e-3).sqrt()
        w=torch.softmax((Zn[:,None]+h)/gam+5*torch.nn.functional.logsigmoid((rad[:,None]-D)/tau+1.5),0);A=1-torch.exp(torch.log(1-a*.995).sum(0))
        out.append((w.T@col)*A[:,None]+BG*(1-A[:,None]));ms.append(A)
    out,ms=torch.stack(out),torch.stack(ms)
    return (out.reshape(len(out),*px.shape[:2],3),ms.reshape(len(ms),*px.shape[:2])) if pick is None else (out,ms)
def sheet(T,P,rad,col,cam,path,dirs=range(16)):
    with torch.no_grad(): im,_=render(P,rad,col,cam,dirs,.25,.5)
    a=torch.cat([torch.cat(list(T[list(dirs)]),1),torch.cat(list(im),1)],0)
    Image.fromarray((a.clamp(0,1).numpy()*255).astype('uint8')).save(path)
from scipy.ndimage import binary_dilation
def near_pixels(m):
    """Pixels on and round the figure, by view."""
    return [torch.tensor(np.flatnonzero(binary_dilation(v.numpy()>0,iterations=7))) for v in m]
def loss_of(P,rad,col,cam,T,m,lens,dirs,tau,gam,near,n=450):
    pick=[near[d][torch.randint(len(near[d]),(n,))] for d in dirs]
    im,A=render(P,rad,col,cam,dirs,tau,gam,pick)
    t=torch.stack([T[d].reshape(-1,3)[p] for d,p in zip(dirs,pick)]);mm=torch.stack([m[d].reshape(-1)[p] for d,p in zip(dirs,pick)])
    L=(im-t).abs().mean()+((A-mm)**2).mean()
    l=(P[BA[:,0]]-P[BA[:,1]]).norm(dim=1)
    return L,((l-lens)**2/(lens+2)).mean()
if __name__=='__main__':
    T,m=load(3,0);near=near_pixels(m);out=str(__import__('pathlib').Path(__file__).parent)
    P=torch.tensor([J[n] for n in N]).float().requires_grad_();rad=rad0.clone().requires_grad_();col=col0.clone().requires_grad_();cam=torch.tensor([np.radians(35.),-.5,0.]).float().requires_grad_()
    lens0=(P[BA[:,0]]-P[BA[:,1]]).norm(dim=1).detach()
    opt=torch.optim.Adam([{'params':[P],'lr':.12},{'params':[rad],'lr':.02},{'params':[col],'lr':.01},{'params':[cam],'lr':.004}])
    t0=time.time();n=int(sys.argv[1])
    for i in range(n):
        u=i/n;dirs=list(range(i%2,16,2));tau=1.2-.8*u;gam=2.5-1.5*u
        L,l=loss_of(P,rad,col,cam,T,m,lens0,dirs,tau,gam,near)
        (L+.004*l*(1-.7*u)+.02*((rad-rad0)**2).mean()+.3*((col-col0)**2).mean()).backward();opt.step();opt.zero_grad()
        if i%100==0: print(i,round(L.item(),4),round(l.item(),3),round(time.time()-t0,1),flush=True)
    print('cam',np.degrees(cam[0].item()),cam[1:].tolist())
    torch.save(dict(P=P.detach(),rad=rad.detach(),col=col.detach(),cam=cam.detach(),names=N),out+'/stand0.pt')
    P=P.detach()
    for a in range(2): sheet(T,P,rad,col,cam,out+f'/fit{a}.png',range(a*8,a*8+8))
    for nn in N: print(nn,[round(v,1) for v in P[I[nn]].tolist()],end='; ')
