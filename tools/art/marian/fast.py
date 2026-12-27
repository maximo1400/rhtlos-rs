"""fast.py ANIM:FRAME.. : the figure in all sixteen directions without Blender's renderer (after guisbourne/fast.py), about a second a picture -> OUT=out2. ALL=1: every distinct pose of poses.npz that is missing; repeats are linked."""
from pathlib import Path
import sys,os,ctypes,time
D=Path(__file__).parent;sys.path.insert(0,str(D))
import bpy,numpy as np
from math import *
from model import build,joints
from PIL import Image
src=(D/'bake.py').read_text();exec(src[src.index("C={'cloak'"):src.index("ROUGH=")])   # the colours
lin=lambda c:[(v/255)**2.2 for v in c]
GAIN=dict(cloak=1.5,hood=1.2,gown=.5,lilac=.5,skin=.8,hand=.8);RIM=dict(lining=.3,skin=.3,hand=.3,gown=.3,lilac=.3,wimple=.3);GLOW=dict(hand=.08,skin=.08,shoe=.08,lining=.9,gown=.22,lilac=.2)
names=list(C);TAB=np.array([sum((lin(c) for c in C[n]),[])+[GAIN.get(n,.8),RIM.get(n,.8),GLOW.get(n,0),.8 if n=='cloak' else 1.,.3 if n in('cloak','hood') else .4,0,0] for n in names],'f');ix={n:i for i,n in enumerate(names)}
u=lambda *v:np.array(v,float)/np.linalg.norm(v)
SUN=u(-.72,-.88,1.);LI=np.array([*SUN,.10,2.25,.16,*u(.8,.5,.5),.2,*u(.7,-1,.45)],'f')
draw=ctypes.CDLL(str(D/'scan.so')).draw;draw.argtypes=[ctypes.c_int]*3+[ctypes.c_void_p]*10
sx=u(-SUN[1],SUN[0],0);sy=np.cross(SUN,sx)
def render(j,cam,path,pad):
    m=build(j);me=bpy.data.meshes.new('m');me.from_pydata([tuple(p) for p in m.v],[],m.f);me.polygons.foreach_set('use_smooth',[True]*len(m.f));me.update();me.set_sharp_from_angle(angle=radians(17));me.calc_loop_triangles();T=me.loop_triangles
    g=lambda a,k,t:(lambda b:(T.foreach_get(a,b),b)[1])(np.empty(k*len(T),t));F=g('vertices',3,'i');L=g('loops',3,'i');pi_=g('polygon_index',1,'i');cn=np.empty(3*len(me.loops),'f');me.corner_normals.foreach_get('vector',cn);N=cn.reshape(-1,3)[L].reshape(-1,3);bpy.data.meshes.remove(me)
    V=np.array(m.v);R=np.array(m.t,'f');Dk=np.array(m.d,'f');M=np.array([ix[q] for q in m.m],'i')[pi_];U=(110+2*pad)*4;sheet=Image.new('RGBA',(4*U,4*U));ls=720
    for d in range(16):
        t=d*pi/8;Q=np.array([[cos(t),sin(t),0],[-sin(t),cos(t),0],[0,0,1]]);v=V@Q.T;n=np.ascontiguousarray(N@Q.T,'f');x,y,z=v.T
        P=np.ascontiguousarray(np.stack([(x+55+pad+cam[1])*8,(-y*.573576-z*.819152+85+pad+cam[2])*8,-y*.819152+z*.573576],1),'f');c=v-v.mean(0);S=np.ascontiguousarray(np.stack([c@sx*4+ls/2,c@sy*4+ls/2,c@SUN],1),'f');b=np.zeros((U,U,4),'B')
        draw(U,len(F)//3,ls,*[a.ctypes.data for a in (P,S,F,n,R,Dk,M,TAB,LI,b)]);sheet.paste(Image.fromarray(b),(d%4*U,d//4*U))
    tmp=D/'tmp'/path.name;sheet.save(tmp,compress_level=2);tmp.replace(path)
if __name__=='__main__':
    z=np.load(D/os.getenv('POSES','poses.npz'));O=D/os.getenv('OUT','out2');O.mkdir(exist_ok=True);pad=int(os.getenv('PAD','40'));jobs=[a.replace(':','_') for a in sys.argv[1:]] or [k for k in z.files if '_' in k and k[0].isdigit()];seen={};t0=time.time();n=0
    for k in jobs:
        key=z[k].tobytes();p=O/f'{k}.png'
        if key in seen: tmp=D/'tmp'/p.name;tmp.unlink(missing_ok=True);tmp.hardlink_to(O/f'{seen[key]}.png');tmp.replace(p);continue
        seen[key]=k;render(joints(z,k),z['cam'],p,pad);n+=1
    print(n,'drawn',len(jobs),'in all',round(time.time()-t0,1),'s')
