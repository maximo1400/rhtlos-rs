"""bake.py POSES.npz OUTDIR ANIM:FRAME... : Lady Marian in all sixteen directions, four samples a pixel of the pack."""
import os,sys,time
from pathlib import Path
from math import *
D=Path(__file__).parent;sys.path[:0]=[str(D),str(D.parent)]
import bpy,numpy as np
from mathutils import Vector
from model import figure,joints
C={'cloak':((26,3,4),(62,20,21),(112,52,54)),'hood':((38,8,9),(80,29,30),(124,55,57)),
'lining':((46,0,48),(98,0,100),(132,0,132)),'inside':((14,3,4),(30,8,10),(50,16,18)),
'gown':((138,134,130),(200,196,190),(232,229,222)),'lilac':((118,108,140),(164,149,181),(200,186,212)),
'trim':((16,4,4),(38,13,12),(64,28,24)),'belt':((20,6,10),(44,16,20),(72,34,34)),'slit':((24,8,4),(58,24,14),(92,46,28)),
'shoe':((26,26,52),(62,62,112),(98,98,160)),'wimple':((150,146,142),(222,216,208),(250,247,240)),
'skin':((168,104,44),(224,164,88),(252,208,140)),'hand':((168,104,44),(224,170,96),(252,216,150))}
ROUGH={}
AO={'skin':.3,'hand':.3,'gown':.4,'lilac':.35,'lining':.2,'wimple':.3}
lin=lambda c,k=1:(*[(v/255)**2.2*k for v in c],1)
def material(n):
    M=bpy.data.materials.new(n);M.use_nodes=True;t=M.node_tree;N=t.nodes;L=t.links;b=N['Principled BSDF']
    def nd(kind,op=None,**kw):
        x=N.new('ShaderNode'+kind)
        if op: x.operation=op
        for k,v in kw.items(): x.inputs[int(k[1:]) if k[0]=='_' else k].default_value=v
        return x
    def maths(op,a,b_): 
        x=nd('Math',op)
        for i,v in enumerate((a,b_)): L.new(v,x.inputs[i]) if hasattr(v,'links') else setattr(x.inputs[i],'default_value',v)
        return x.outputs[0]
    b.inputs['Roughness'].default_value=ROUGH.get(n,.85);b.inputs['Specular IOR Level'].default_value=.25 if n in ROUGH else .045
    if n=='brass': b.inputs['Metallic'].default_value=.5
    if n in('eye','white','string','bowstring','lip'): b.inputs['Base Color'].default_value=lin(C[n][1]);return M
    a=N.new('ShaderNodeAttribute');a.attribute_name='rest';dk=N.new('ShaderNodeAttribute');dk.attribute_name='shade'
    def noise(scale,detail,stretch=(1,1,1)):
        m=nd('Mapping',Scale=stretch);L.new(a.outputs['Vector'],m.inputs['Vector']);x=nd('TexNoise',Scale=scale,Detail=detail);L.new(m.outputs[0],x.inputs['Vector']);return x.outputs['Fac']
    # Noise hangs on the body, so it never crawls. The staff varies only along its length.
    st={'staff':(.02,.02,1),'bow':(.1,.1,.6),'bowhand':(.1,.1,.6),'hair':(1,1,.18),'feather':(1,1,.18),'fletch':(1,1,.3),'cloak':(1,1,.8),'mantle':(.6,.6,1.2),'hat':(1,1,1.4)}.get(n,(1,1,1))
    big=noise(.17 if n=='staff' else .42,2,st);small=noise(.8 if n=='staff' else 1.5,2,st);mix=maths('ADD',maths('MULTIPLY',big,.62),maths('MULTIPLY',small,.38))
    gain={'skin':1.2,'hand':1.2,'cloak':2.7,'hood':2.,'gown':.7,'lilac':.7,'staff':2.4,'mantle':3.2,'tunic':3.,'hat':2.,'brim':2.8,'fletch':3}.get(n,1.7)
    f=maths('ADD',maths('MULTIPLY',maths('SUBTRACT',mix,.5),gain),.5);f=maths('SUBTRACT',f,dk.outputs['Fac'])
    r=nd('ValToRGB');e=r.color_ramp.elements;e[0].position=0;e[1].position=1;e[0].color=lin(C[n][0]);e[1].color=lin(C[n][2]);x=e.new(.5);x.color=lin(C[n][1]);L.new(f,r.inputs['Fac'])
    # Creases and rims go to near black: ambient occlusion, then the turn of the surface.
    ao=nd('AmbientOcclusion',Distance=4.);ao.samples=3;ao.only_local=False
    k=nd('MapRange',**{'From Min':.12,'From Max':.72});L.new(ao.outputs['AO'],k.inputs['Value']);lw=nd('LayerWeight',Blend=.4)
    rim=maths('MULTIPLY',maths('POWER',lw.outputs['Facing'],2.2),.3 if n in('lining','skin','hand','gown','lilac','wimple') else .8);s=maths('MULTIPLY',maths('SUBTRACT',1,k.outputs[0]),AO.get(n,.92))
    s=maths('SUBTRACT',1,maths('MULTIPLY',maths('SUBTRACT',1,s),maths('SUBTRACT',1,rim)))
    g=nd('Mix');g.data_type='RGBA';L.new(s,g.inputs['Factor']);L.new(r.outputs['Color'],g.inputs[6]);g.inputs[7].default_value=lin(C[n][0],.06);L.new(g.outputs[2],b.inputs['Base Color'])
    if n=='feather': b.inputs['Emission Color'].default_value=lin(C[n][1]);b.inputs['Emission Strength'].default_value=.35
    if n in ('hand','skin','shoe','lining','gown','lilac'): b.inputs['Emission Color'].default_value=lin(C[n][1]);b.inputs['Emission Strength'].default_value={'lining':.9,'gown':.15,'lilac':.18}.get(n,.08)   # stays light in a cast shadow, as painted
    if n not in('skin','hand','staff'):
        bp=nd('Bump',Strength=.05 if n=='cloak' else .12,Distance=2.2 if n in('mantle','tunic','skirt') else 1.2);L.new(mix,bp.inputs['Height']);L.new(bp.outputs[0],b.inputs['Normal'])
    return M
def outline(n):
    """The dark brown line the original has round every part: a shell a little outside the body, of which only the far side shows."""
    M=bpy.data.materials.new('line '+n);M.use_nodes=True;N=M.node_tree.nodes;L=M.node_tree.links;N.clear();o=N.new('ShaderNodeOutputMaterial');m=N.new('ShaderNodeMixShader');g=N.new('ShaderNodeNewGeometry');T=N.new('ShaderNodeBsdfTransparent');e=N.new('ShaderNodeEmission')
    d=C[n][0];c=[(.45*v+.55*w) for v,w in zip(d,(46,26,6))];e.inputs[0].default_value=lin(c,.3);L.new(g.outputs['Backfacing'],m.inputs[0]);L.new(T.outputs[0],m.inputs[1]);L.new(e.outputs[0],m.inputs[2]);L.new(m.outputs[0],o.inputs[0]);return M
SHARP=float(os.environ.get('SHARP','17'));Q=int(os.environ.get('Q','2'))   # samples along a pixel of the pack
E_=radians(35.);PAD=int(os.environ.get('PAD','40'));U=110+2*PAD;SC=2*Q     # pixels per unit
bpy.ops.wm.read_factory_settings(use_empty=True);S=bpy.context.scene;S.render.engine='CYCLES';S.render.threads_mode='FIXED';S.render.threads=int(os.environ.get('THREADS','2'))
S.render.film_transparent=True;S.render.dither_intensity=0;S.render.resolution_x=S.render.resolution_y=4*U*SC;S.view_settings.view_transform='Standard'
S.cycles.samples=int(os.environ.get('SAMPLES','8'));S.cycles.use_denoising=False;S.cycles.max_bounces=2;S.cycles.transparent_max_bounces=24;S.cycles.use_adaptive_sampling=False;S.cycles.filter_width=1.0
S.world=bpy.data.worlds.new('w');S.world.use_nodes=True;S.world.node_tree.nodes['Background'].inputs[0].default_value=(.62,.66,.68,1);S.world.node_tree.nodes['Background'].inputs[1].default_value=.06
bpy.ops.object.camera_add(location=(0,-1200*cos(E_),1200*sin(E_)),rotation=(radians(90)-E_,0,0));S.camera=bpy.context.object;S.camera.data.type='ORTHO';S.camera.data.ortho_scale=4*U;S.camera.data.clip_end=4000
for d,e,c,cast in (((-.72,-.88,1.0),7.6,(1,.96,.86),1),((.8,.5,.5),.5,(.95,.97,1),1),((.7,-1,.45),.62,(1,.98,.9),0)):   # the last fills the cast shadows
    bpy.ops.object.light_add(type='SUN',rotation=Vector(d).to_track_quat('Z','Y').to_euler());l=bpy.context.object.data;l.energy,l.color,l.angle=e,c,.08;l.use_shadow=bool(cast)
mats={n:material(n) for n in C};lines={n:outline(n) for n in C}
def mesh(v,m,M):
    me=bpy.data.meshes.new('tuck');me.from_pydata([tuple(p) for p in v],[],m.f);used=list(dict.fromkeys(m.m));[me.materials.append(M[u]) for u in used];ix={u:i for i,u in enumerate(used)}
    me.polygons.foreach_set('material_index',[ix[u] for u in m.m]);me.polygons.foreach_set('use_smooth',[True]*len(m.f));me.update();me.set_sharp_from_angle(angle=radians(SHARP)) if SHARP else 0;return me
z=np.load(sys.argv[1]);names=list(z['names']);cam=z['cam'];out=Path(sys.argv[2]);out.mkdir(exist_ok=True,parents=True)
for job in sys.argv[3:]:
    t0=time.time();a,k=job.split(':');m=figure(joints(z,f'{a}_{k}'))
    me=mesh(m.v,m,mats);at=me.attributes.new('rest','FLOAT_VECTOR','POINT');at.data.foreach_set('vector',np.array(m.t,'f').ravel());at=me.attributes.new('shade','FLOAT','POINT');at.data.foreach_set('value',np.array(m.d,'f'))
    nr=np.zeros(3*len(m.v),'f');me.vertices.foreach_get('normal',nr);sh=mesh(np.array(m.v)+nr.reshape(-1,3)*np.array(m.w)[:,None],m,lines)
    ob=[]
    for d in range(16):
        gx,gy=d%4*U+55+PAD+cam[1],d//4*U+85+PAD+cam[2]
        for q in (me,sh):
            o=bpy.data.objects.new(f'd{d}',q);S.collection.objects.link(o);ob.append(o);o.rotation_euler.z=-d*tau/16;o.location=(gx-2*U,(2*U-gy)/sin(E_),0)
        o.visible_shadow=o.visible_diffuse=o.visible_glossy=o.visible_transmission=False
    S.render.filepath=str(out/f'{a}_{k}.png');bpy.ops.render.render(write_still=True)
    for o in ob: bpy.data.objects.remove(o)
    bpy.data.meshes.remove(me);bpy.data.meshes.remove(sh);print(job,round(time.time()-t0,1),flush=True)
