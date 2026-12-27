"""Blender mesh triangulation and normals, deterministic 2x2 supersampling."""
from pathlib import Path
import sys,os,ctypes,time
D=Path(__file__).parent;sys.path.insert(0,str(D))
import bpy
from model import *
from PIL import Image
from colors import C as colors
colors.update(tab=[[20,0,3],[180,0,29],[255,0,55]],plate=[[12,15,16],[96,109,112],[251,253,255]],hair=[[5,6,6],[22,21,18],[51,56,55]],lock=[[13,13,12],[49,49,45],[91,97,93]],blade=[[46,54,59],[163,178,186],[255,255,250]])
draw=ctypes.CDLL(str(D/'scan.so')).draw
draw.argtypes=[ctypes.c_int]*2+[ctypes.c_void_p]*4
def render(j,cam,path,pad):
 m=build(j);me=bpy.data.meshes.new('Guy');me.from_pydata(m.v,[],m.f);me.update();me.calc_loop_triangles()
 T=me.loop_triangles;F=np.empty(3*len(T),'i');T.foreach_get('vertices',F);F=F.reshape(-1,3)
 idx=np.empty(len(T),'i');T.foreach_get('polygon_index',idx);tags=np.array(m.m)[idx];V=np.array(m.v)
 N=np.empty(3*len(T),'f');T.foreach_get('normal',N);N=N.reshape(-1,3)
 bpy.data.meshes.remove(me)
 shade=np.asarray(m.d)[F].mean(1);C=np.array([colors[n] for n in m.m])[idx]
 width=(110+2*pad)*4;sheet=Image.new('RGBA',(width*4,width*4))
 for d in range(16):
  t=d*pi/8;R=A([cos(t),sin(t),0],[-sin(t),cos(t),0],[0,0,1])
  v=V@R.T;n=N@R.T;cx,cy,cz=v.T
  P=np.ascontiguousarray(np.stack([(cx+55+pad+cam[1])*8,(-cy*.573576-cz*.819152+85+pad+cam[2])*8,-cy*.819152+cz*.573576],1),'f')
  toward=n@A(0,-.819152,.573576);n[toward<0]*=-1
  light=n@unit(A(-.63,-.74,1.14));spec=np.maximum(0,n@unit(A(-.36,-1.42,1.58)))**16
  k=.27+.62*light+.16*abs(toward)-shade
  metal=(tags=='plate')|(tags=='mail')|(tags=='blade')
  k[metal]=.18+.43*light[metal]+.23*abs(toward[metal])+.54*spec[metal]
  steel=tags=='blade';k[steel]=np.maximum(k[steel],.4)*.6+.42
  red=tags=='tab';k[red]=.15+.81*light[red]+.18*abs(toward[red])-shade[red]
  k[tags=='lion']=.54+.27*light[tags=='lion']
  k=np.clip(k,0,1)[:,None]
  rgb=np.ascontiguousarray(C[:,0]+np.minimum(2*k,1)*(C[:,1]-C[:,0])+np.maximum(2*k-1,0)*(C[:,2]-C[:,1]),'f')
  b=np.zeros((width,width,4),'B')
  draw(width,len(F),*[a.ctypes.data for a in (P,F,rgb,b)])
  sheet.paste(Image.fromarray(b),(d%4*width,d//4*width))
 sheet.save(path,compress_level=2)
if __name__=='__main__':
 z=np.load(D/'poses.npz')
 for key in sys.argv[1:]:
  t=time.time();render(joints(z,key),z['cam'],D/'out2'/f'{key}.png',int(os.getenv('PAD','0')));print(key,round(time.time()-t,2),flush=True)
