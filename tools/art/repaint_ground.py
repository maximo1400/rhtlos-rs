"""Repaint a whole backdrop at twice its size (engine/art/remade/ground), with an image generator in the middle.

repaint_ground.py cut  ORIGINAL.png DIR [COLS ROWS TILE]   writes DIR/inN.png, overlapping crops of the original at 2x
   ... repaint each inN.png straight over itself with a generator, as DIR/genN.png (any size) ...
repaint_ground.py join ORIGINAL.png DIR [COLS ROWS TILE [STIFF]]   writes DIR/ground.png
repaint_ground.py light DAY.png NIGHT.png PAINTED OUT.png  writes the painted day in the light of the original's night or fog

`light` spares painting a town three times. It only suits places that differ in light alone. `join` warps every painting back onto its crop, takes the large-scale light from the original, and joins the tiles
along the quietest seams. Defaults: 3 2 1088, for a 1408x960 backdrop; 3 2 1280 suits 1792x1152. STIFF, 40: over how many
pairs of pixels a painting is bent as a whole; the forest's pictures were joined with 0, which bends roofs and walls. Method and
registration by GPT Astra. Needs numpy, pillow and scipy.

The prompt that worked: "Paint an exquisite high definition restoration DIRECTLY OVER this exact square crop of a 2002
isometric adventure game's autumn forest backdrop. Trace all forms in place with pixel-perfect fidelity. Keep the
identical crop, scale, borders, high camera, every object and shadow exactly where it is. ... fine old master gouache
realism ... tiny overlapping irregular almond-shaped leaves in dense sprays, just 5-9 pixels long, never larger than the
input leaves, NO star shapes ... No additions."
"""
import os, sys
from concurrent.futures import ThreadPoolExecutor
import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter as g, map_coordinates as sample, uniform_filter as box

def blur(a,s):
    return g(a,s,axes=(0,1),truncate=3)
def flow(a,b,stiff):
    """How far each point of b lies from its place in a, on a grid of half a's size. After every step the field is
    made nearly a plane over `stiff` points around (0: as it comes): else it takes a row of tiles for the next and bends the roof."""
    h,w=a.shape[:2]
    grid=np.indices((h//2,w//2),dtype='f')
    scale=np.array(b.shape[:2],dtype='f')[:,None,None]/np.array([h,w],dtype='f')[:,None,None]
    d=grid*0
    ref=blur(a.mean(2),1)[::2,::2]
    mov=sample(blur(b.mean(2),1),(2*grid+.5)*scale-.5,order=1)
    for s,r in [(5,29),(3,21),(1.6,15),(1,11)]:
        def norm(x):
            z=blur(x,s)-blur(x,s*4)
            return z/(blur(z*z,s*4)+90)**.5
        u,v=norm(ref),norm(mov)
        for k in range(3):
            t=sample(v,grid+d,order=1,mode='nearest')
            y,x=np.gradient((t+u)*.5)
            e=u-t
            def avg(f): return box(box(f,r),r)
            xx,yy,xy,xe,ye=map(avg,[x*x,y*y,x*y,x*e,y*e])
            m=.004/s**2
            xx+=m; yy+=m
            det=xx*yy-xy*xy
            step=np.stack([(xx*ye-xy*xe)/det,(yy*xe-xy*ye)/det])
            d=g(d+.65*np.clip(step,-s,s),(0,r*.35,r*.35))
            if stiff:
                d=planes(d,np.exp(-e*e),stiff)
    return d
def planes(d,trust,size):
    """The plane that fits d best around each point; what lies far off it counts little."""
    q=4
    h,w=d.shape[1:]
    y,x=np.mgrid[:h:q,:w:q]
    ones=(np.ones(y.shape),(x-w/2)/size,(y-h/2)/size)
    coarse,trust=d[:,::q,::q].astype('d'),trust[::q,::q].astype('d')
    def around(f): return g(f,size/q,mode='constant',truncate=3)
    weight=trust
    for k in range(4):
        left=np.stack([[around(weight*p*r) for r in ones] for p in ones]).transpose(2,3,0,1)+1e-9*np.eye(3)
        fit=[]
        for c in coarse:
            right=np.stack([around(weight*p*c) for p in ones],-1)
            fit.append((np.linalg.solve(left,right[...,None])[...,0]*np.stack(ones,-1)).sum(-1))
        off=np.hypot(*(coarse-fit))
        weight=trust/(1+(off/.7)**2)**2
    at=np.indices((h,w),dtype='f')/q
    return np.stack([sample(f.astype('f'),at,order=1,mode='nearest') for f in fit])
def settle(a,b,stiff,loose):
    """The stiff field, but where the painter moved something the loose one, if a and b are clearly more alike with it."""
    h,w=stiff.shape[1:]
    scale=np.array(b.shape[:2],dtype='f')[:,None,None]/np.array(a.shape[:2],dtype='f')[:,None,None]
    grid=np.indices((h,w),dtype='f')
    def marks(x): return g(x,1)-g(x,5)
    u=marks(blur(a.mean(2),1)[::2,::2])
    b=blur(b.mean(2),1)
    def alike(d):
        v=marks(sample(b,(2*(grid+d)+.5)*scale-.5,order=1,mode='nearest'))
        return g(u*v,14)/np.sqrt(g(u*u,14)*g(v*v,14)+4)
    share=g(np.clip((alike(loose)-alike(stiff)-.03)/.05,0,1),10)
    return stiff+share*(loose-stiff)
def warp(a,b,d):
    """b, painted at any size, on a's points."""
    h,w=a.shape[:2]
    scale=np.array(b.shape[:2],dtype='f')[:,None,None]/np.array([h,w],dtype='f')[:,None,None]
    full=np.indices((h,w),dtype='f')
    delta=np.stack([sample(t,full/2,order=1,mode='nearest') for t in d])*2
    coords=(full+delta+.5)*scale-.5
    print('shift',np.percentile(np.linalg.norm(delta,axis=0),[50,90,100]),flush=True)
    return np.stack([sample(c,coords,order=3,mode='reflect') for c in b.transpose(2,0,1)],2)
def register(a,b,stiff):
    d=flow(a,b,stiff)
    return warp(a,b,settle(a,b,d,flow(a,b,stiff/2)) if stiff else d)
def tone(a,b):
    # Preserve painted high frequencies and use source illumination at larger scales.
    diff=a-b
    return b+.43*blur(diff,3)+.37*blur(diff,8)+.20*blur(diff,18)
def join(a,b,n):
    left,right=a[:,-n:],b[:,:n]
    h=len(left)
    cost=blur(abs(left-right).mean(2),2)+12*((np.arange(n)-n/2)/(n/2))**4
    cost[:,:20]=cost[:,-20:]=1e6
    path=np.zeros_like(cost,dtype='i')
    for y in range(1,h):
        p=np.pad(cost[y-1],1,constant_values=1e9)
        opts=np.stack((p[:-2],p[1:-1],p[2:]))
        path[y]=opts.argmin(0)-1
        cost[y]+=opts.min(0)
    j=cost[-1].argmin()
    seam=np.zeros(h)
    for y in reversed(range(h)):
        seam[y]=j
        j+=path[y,j]
    mask=blur((np.arange(n)>seam[:,None]).astype('f'),5)[:,:,None]
    return np.concatenate([a[:,:-n],left*(1-mask)+right*mask,b[:,n:]],1)

def light(day, other, painted):
    """How the original's colours change from day to `other`, on the painting: sharper at lamps and windows, with
    the wider light mixed in so that the original's grain does not come along."""
    def change(s):
        return np.clip((blur(other, s) + 6) / (blur(day, s) + 6), 0, 4)
    return painted * (.6 * change(3) + .4 * change(9))


def main():
    if sys.argv[1] == 'light':
        painted = Image.open(sys.argv[4]).convert('RGB')
        day, other = (np.asarray(Image.open(f).convert('RGB').resize(painted.size, Image.LANCZOS), np.float32) for f in sys.argv[2:4])
        out = light(day, other, np.asarray(painted, np.float32))
        Image.fromarray(np.clip(out + .5, 0, 255).astype('uint8')).save(sys.argv[5])
        return
    what, original, folder = sys.argv[1:4]
    cols, rows, size = map(int, sys.argv[4:7]) if len(sys.argv) > 6 else (3, 2, 1088)
    stiff = float(sys.argv[7]) if len(sys.argv) > 7 else 40
    im = Image.open(original).convert('RGB')
    if '2x' not in os.path.basename(original):  # a file named so is at twice the size already
        im = im.resize((im.width * 2, im.height * 2), Image.LANCZOS)
    def starts(length, n):
        return [round((length - size) * i / max(n - 1, 1)) for i in range(n)]
    xs, ys = starts(im.width, cols), starts(im.height, rows)
    crops = [im.crop((x, y, x + size, y + size)) for y in ys for x in xs]
    if what == 'cut':
        for i, c in enumerate(crops):
            c.save(f'{folder}/in{i}.png')
        return
    def tile(i):
        a = np.asarray(crops[i], np.float32)
        return tone(a, register(a, np.asarray(Image.open(f'{folder}/gen{i}.png').convert('RGB'), np.float32), stiff))
    with ThreadPoolExecutor(min(4, os.cpu_count())) as pool:
        tiles = list(pool.map(tile, range(len(crops))))
    def chain(parts, at):
        out = parts[0]
        for k in range(1, len(parts)):
            out = join(out, parts[k], at[k - 1] + size - at[k])
        return out
    lines = [chain(tiles[r * cols:(r + 1) * cols], xs).swapaxes(0, 1) for r in range(rows)]
    out = chain(lines, ys).swapaxes(0, 1)
    Image.fromarray(np.clip(out + .5, 0, 255).astype('uint8')).save(f'{folder}/ground.png')


if __name__ == '__main__':
    main()
