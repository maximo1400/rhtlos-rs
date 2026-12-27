"""bake.py POSES.npz OUTDIR ANIM:FRAME... : Robin in his town clothes in all sixteen directions, four samples a pixel of the pack."""
import os,sys,time
from pathlib import Path
from math import *
D=Path(__file__).parent;sys.path[:0]=[str(D),str(D.parent)]
import bpy,numpy as np
from mathutils import Vector
from model import figure,joints
# Three tones a material, as the original paints them: shade, body, light.
C={'hose':((12,8,3),(62,46,24),(136,114,76)),'skirt':((14,6,0),(98,56,8),(184,120,30)),'mantle':((5,3,0),(74,54,29),(142,114,76)),'tunic':((5,2,0),(38,24,8),(96,64,24)),
 'sleeve':((8,28,20),(44,98,70),(80,154,114)),'glove':((5,2,0),(33,22,6),(66,48,18)),'shaft':((10,4,0),(76,41,4),(140,82,15)),'quiver':((8,4,1),(56,36,18),(100,72,40)),'toe':((28,13,1),(102,60,9),(156,98,25)),'cuff':((10,5,0),(74,44,8),(150,96,28)),'sole':((40,24,10),(122,82,40),(166,118,64)),
 'hat':((34,40,16),(92,100,50),(154,154,96)),'brim':((58,42,18),(134,112,66),(202,172,118)),'band':((26,28,12),(48,54,24),(74,78,40)),'trim':((18,56,40),(56,122,92),(92,170,130)),
 'boot':((48,24,5),(108,68,14),(162,114,42)),'belt':((22,12,5),(52,30,12),(84,52,24)),'leather':((26,14,5),(88,56,26),(138,96,52)),'strap':((36,20,8),(78,48,22),(116,78,44)),'scabbard':((10,5,2),(44,26,12),(82,52,26)),
 'staff':((104,68,32),(168,126,80),(216,186,136)),'bow':((70,38,12),(158,104,54),(224,174,108)),'fletch':((84,52,24),(160,116,66),(206,166,112)),'plume':((120,112,98),(206,200,186),(236,232,222)),'cloak':((14,7,0),(84,49,9),(156,97,29)),'hollow':((6,3,0),(14,8,3),(26,15,6)),'lining':((10,22,14),(44,82,54),(76,134,92)),'steel':((150,144,126),(208,202,186),(250,248,242)),'guard':((14,7,3),(58,36,16),(112,74,36)),
 'hair':((10,6,4),(26,17,11),(48,33,22)),'skin':((176,122,80),(214,162,114),(230,184,136)),'hand':((190,140,92),(228,188,136),(240,208,158)),
 'brass':((120,80,24),(204,154,62),(230,190,100)),'feather':((170,6,4),(222,10,6),(236,20,12)),'white':((214,208,194),)*3,'eye':((20,15,14),)*3,'lip':((160,86,68),)*3,'string':((232,184,118),)*3,
 'bowhand':((78,50,18),(134,98,52),(184,146,88)),'bowstring':((104,70,36),)*3}   # the bow while he holds it
ROUGH={'boot':.5,'belt':.5,'brass':.28,'bracer':.55,'skin':.55,'hand':.6,'eye':.15,'staff':.6,'bow':.45,'bowhand':.6,'toe':.6,'steel':.25}
AO={'mantle':1.1,'tunic':1.15,'skin':.45,'hand':.6,'white':0,'eye':0,'lip':0,'feather':.3,'staff':.6}   # how black the creases get; 1 elsewhere
SIDE={'cloak':.62,'skirt':.35,'mantle':.35,'tunic':.3,'hose':.25,'shaft':.25,'cuff':.25,'glove':.2,'sleeve':.2}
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
    b.inputs['Roughness'].default_value=ROUGH.get(n,.85);b.inputs['Specular IOR Level'].default_value=.25 if n in ROUGH else .08
    if n in('brass','steel'): b.inputs['Metallic'].default_value=.5
    if n in('eye','white','string','bowstring','lip'): b.inputs['Base Color'].default_value=lin(C[n][1]);return M
    a=N.new('ShaderNodeAttribute');a.attribute_name='rest';dk=N.new('ShaderNodeAttribute');dk.attribute_name='shade'
    def noise(scale,detail,stretch=(1,1,1)):
        m=nd('Mapping',Scale=stretch);L.new(a.outputs['Vector'],m.inputs['Vector']);x=nd('TexNoise',Scale=scale,Detail=detail);L.new(m.outputs[0],x.inputs['Vector']);return x.outputs['Fac']
    # Noise hangs on the body, so it never crawls. The staff varies only along its length.
    st={'staff':(.02,.02,1),'bow':(.1,.1,.6),'bowhand':(.1,.1,.6),'hair':(1,1,.18),'feather':(1,1,.18),'fletch':(1,1,.3),'mantle':(.6,.6,1.2),'cloak':(1.7,1.7,.4),'hat':(1,1,1.4)}.get(n,(1,1,1))
    big=noise(.17 if n=='staff' else .42,2,st);small=noise(.8 if n=='staff' else 1.5,2,(.5,.5,3.) if n=='cloak' else st);mix=maths('ADD',maths('MULTIPLY',big,.62),maths('MULTIPLY',small,.38))
    gain={'cloak':2.5,'sleeve':2.,'toe':1.8,'hose':3.,'shaft':2.8,'cuff':2.8,'skirt':2.2,'skin':1.2,'hand':1.2,'staff':2.4,'mantle':3.2,'tunic':3.,'hat':2.,'brim':2.8,'fletch':3}.get(n,2.2)
    f=maths('ADD',maths('MULTIPLY',maths('SUBTRACT',mix,.5),gain),.5);f=maths('SUBTRACT',f,dk.outputs['Fac'])
    if n in SIDE:   # the side away from the light, right in every view, falls into the dark
        gn=nd('NewGeometry');sx=nd('SeparateXYZ');L.new(gn.outputs['Normal'],sx.inputs[0]);mr=nd('MapRange',**{'From Min':.15,'From Max':.95});L.new(sx.outputs[0],mr.inputs['Value']);f=maths('SUBTRACT',f,maths('MULTIPLY',mr.outputs[0],SIDE[n]))
    r=nd('ValToRGB');e=r.color_ramp.elements;e[0].position=0;e[1].position=1;e[0].color=lin(C[n][0]);e[1].color=lin(C[n][2]);x=e.new(.5);x.color=lin(C[n][1]);L.new(f,r.inputs['Fac'])
    # Creases and rims go to near black: ambient occlusion, then the turn of the surface.
    ao=nd('AmbientOcclusion',Distance=4.);ao.samples=3;ao.only_local=False
    k=nd('MapRange',**{'From Min':.12,'From Max':.72});L.new(ao.outputs['AO'],k.inputs['Value']);lw=nd('LayerWeight',Blend=.4)
    rim=maths('MULTIPLY',maths('POWER',lw.outputs['Facing'],2.2),.35 if n in('skin','hand','staff','feather') else .75);s=maths('MULTIPLY',maths('SUBTRACT',1,k.outputs[0]),AO.get(n,.92))
    s=maths('SUBTRACT',1,maths('MULTIPLY',maths('SUBTRACT',1,s),maths('SUBTRACT',1,rim)))
    g=nd('Mix');g.data_type='RGBA';L.new(s,g.inputs['Factor']);L.new(r.outputs['Color'],g.inputs[6]);g.inputs[7].default_value=lin(C[n][0],.06);L.new(g.outputs[2],b.inputs['Base Color'])
    if n=='feather': b.inputs['Emission Color'].default_value=lin(C[n][1]);b.inputs['Emission Strength'].default_value=.35
    if n=='hand': b.inputs['Emission Color'].default_value=lin(C[n][1]);b.inputs['Emission Strength'].default_value=.12   # stays light in a cast shadow, as painted
    if n not in('skin','hand','staff'):
        bp=nd('Bump',Strength=.3,Distance=2.2 if n in('mantle','tunic','skirt','sleeve','cloak') else 1.2);L.new(mix,bp.inputs['Height']);L.new(bp.outputs[0],b.inputs['Normal'])
    return M
def outline(n):
    """The dark brown line the original has round every part: a shell a little outside the body, of which only the far side shows."""
    M=bpy.data.materials.new('line '+n);M.use_nodes=True;N=M.node_tree.nodes;L=M.node_tree.links;N.clear();o=N.new('ShaderNodeOutputMaterial');m=N.new('ShaderNodeMixShader');g=N.new('ShaderNodeNewGeometry');T=N.new('ShaderNodeBsdfTransparent');e=N.new('ShaderNodeEmission')
    d=C[n][0];c=[(.45*v+.55*w) for v,w in zip(d,(46,26,6))];e.inputs[0].default_value=lin(c,.3);L.new(g.outputs['Backfacing'],m.inputs[0]);L.new(T.outputs[0],m.inputs[1]);L.new(e.outputs[0],m.inputs[2]);L.new(m.outputs[0],o.inputs[0]);return M
SHARP=float(os.environ.get('SHARP','24'));Q=int(os.environ.get('Q','2'))   # samples along a pixel of the pack
E_=radians(35.);PAD=int(os.environ.get('PAD','0'));U=110+2*PAD;SC=2*Q     # pixels per unit
bpy.ops.wm.read_factory_settings(use_empty=True);S=bpy.context.scene;S.render.engine='CYCLES';S.render.threads_mode='FIXED';S.render.threads=int(os.environ.get('THREADS','4'))
S.render.film_transparent=True;S.render.dither_intensity=0;S.render.resolution_x=S.render.resolution_y=4*U*SC;S.view_settings.view_transform='Standard'
S.cycles.samples=int(os.environ.get('SAMPLES','12'));S.cycles.use_denoising=False;S.cycles.max_bounces=2;S.cycles.transparent_max_bounces=24;S.cycles.use_adaptive_sampling=False;S.cycles.filter_width=1.0
S.world=bpy.data.worlds.new('w');S.world.use_nodes=True;S.world.node_tree.nodes['Background'].inputs[0].default_value=(.62,.72,.9,1);S.world.node_tree.nodes['Background'].inputs[1].default_value=.14
bpy.ops.object.camera_add(location=(0,-1200*cos(E_),1200*sin(E_)),rotation=(radians(90)-E_,0,0));S.camera=bpy.context.object;S.camera.data.type='ORTHO';S.camera.data.ortho_scale=4*U;S.camera.data.clip_end=4000
for d,e,c,cast in (((-.55,-.95,1.05),8.4,(1,.96,.86),1),((.8,.5,.5),.9,(.95,.97,1),1),((.7,-1,.45),1.0,(1,.98,.9),0)):   # the last fills the cast shadows
    bpy.ops.object.light_add(type='SUN',rotation=Vector(d).to_track_quat('Z','Y').to_euler());l=bpy.context.object.data;l.energy,l.color,l.angle=e,c,.08;l.use_shadow=bool(cast)
mats={n:material(n) for n in C};lines={n:outline(n) for n in C}
def mesh(v,m,M):
    me=bpy.data.meshes.new('robin');me.from_pydata([tuple(p) for p in v],[],m.f);used=list(dict.fromkeys(m.m));[me.materials.append(M[u]) for u in used];ix={u:i for i,u in enumerate(used)}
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
