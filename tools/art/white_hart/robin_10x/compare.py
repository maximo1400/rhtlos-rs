"""Use the production painter twice, keeping its camera and light identical per pair."""
from pathlib import Path
from time import perf_counter
import numpy as np
from PIL import Image, ImageDraw, ImageFont
import paint
import sculpt
import model

OUT = Path(__file__).resolve().parents[4]/'review/folklore'
KEY = '134_0'
BG = '#283533'
INK = '#fff1d5'
GOLD = '#eac078'


def sprite(frame,names):
    tone,material,y,x = frame
    rgba = np.zeros((*tone.shape,4),np.uint8)
    for i,name in enumerate(names):
        mask = material==i
        if not mask.any():
            continue
        ramp = paint.ramp(name)
        for k in range(3):
            rgba[mask,k] = np.interp(tone[mask],np.linspace(0,1,33),ramp[:,k]).clip(0,255)
        rgba[mask,3] = 255
    return Image.fromarray(rgba),x,y


def render(mesh,scale,dirs):
    paint.Q = scale
    paint.build = lambda j: mesh
    frames,names,_ = paint.tones(KEY,dirs=dirs)
    return [sprite(frame,names) for frame in frames]


def label(canvas,pos,string,size,color=INK):
    font = ImageFont.truetype('LiberationSans-Bold.ttf',size)
    ImageDraw.Draw(canvas).text(pos,string,font=font,fill=color)


def sheet(name,title,rows,cols,w,h):
    canvas = Image.new('RGB',(w*cols+32,2*h+118),BG)
    label(canvas,(20,12),title,21,GOLD)
    for i,(count,images) in enumerate(rows):
        y = 50+i*(h+32)
        label(canvas,(20,y),('WHITE HART' if i==0 else 'EXPERIMENT')+f'    /    {count:,} triangles',15)
        for k,im in enumerate(images):
            canvas.paste(im,(16+k*w+(w-im.width)//2,y+24+(h-im.height)//2),im)
    canvas.save(OUT/f'robin-10x-{name}.png')


def main():
    game,detail,study = [],[],[]
    for build in (model.build,sculpt.build):
        t = perf_counter()
        mesh = build(model.joints(paint.z,KEY))
        elapsed = perf_counter()-t
        count = sum(len(face)-2 for face in mesh.f)
        assert len(mesh.f)==len(mesh.m) and np.isfinite(mesh.v).all()
        assert len(mesh.v)==len(mesh.t)==len(mesh.d)==len(mesh.w)
        print(build.__module__,len(mesh.v),count,'build',round(elapsed,3),flush=True)
        t = perf_counter()
        frames = render(mesh,4,range(16))
        print('16 directions at 4x including mesh conversion',round(perf_counter()-t,3),flush=True)
        images = []
        for d in (8,6,4,0):
            im = frames[d][0]
            images.extend([im.resize((round(im.width*s/4),round(im.height*s/4)),Image.Resampling.LANCZOS) for s in (1,2)])
        game.append((count,images))
        detail.append((count,[im for im,_,_ in render(mesh,14,[8,6,0])]))
        # Rotate about the head for a lower viewing angle. Same light and
        # projection on both meshes. Centre the detail crops on fitted joints.
        j = model.joints(paint.z,KEY)
        v = np.array(mesh.v)
        pivot = mesh.hq[0]
        a = np.radians(25)
        rot = np.array([[1,0,0],[0,np.cos(a),-np.sin(a)],[0,np.sin(a),np.cos(a)]])
        crops = []
        for d,center in zip([8,6,5],[pivot,pivot,j['wrR']]):
            angle = d*np.pi/8
            ca,sa = np.cos(angle),np.sin(angle)
            view = np.array([[ca,sa,0],[-sa,ca,0],[0,0,1]])
            turn = np.eye(3) if d==5 else view.T@rot.T@view
            mesh.v = (v-pivot)@turn.T+pivot
            im,x,y = render(mesh,24,[d])[0]
            p = turn@(center-pivot)+pivot
            cx = round((55+paint.cam[1]+p[0]*np.cos(angle)+p[1]*np.sin(angle))*24)-x
            cy = round((85+paint.cam[2]-.573576*(-p[0]*np.sin(angle)+p[1]*np.cos(angle))-.819152*p[2]*1.031)*24)-y
            crops.append(im.crop((cx-218,cy-209,cx+218,cy+270)))
        study.append((count,crops))
    sheet('game','ROBIN    /    1× and 2× from the 4× bake',game,8,113,140)
    sheet('detail','ROBIN    /    Game camera   ·   14× render',detail,3,510,1030)
    sheet('study','ROBIN    /    Sculpt study   ·   24× render',study,3,450,482)


if __name__=='__main__':
    main()
