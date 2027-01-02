"""White Hart costume over Robin's existing rig. Units are original bank pixels."""
from base_robin import body, joints, unit, lerp, curve, tau, sin, cos, FACES, fine
import numpy as np

# The cap and feather can extend above the original frame. Carried poses keep their masks.
allow_margin = True

# This build uses a private copy of the rig. Round the shoulder and sleeve
# silhouette, leaving the flatter facets on the boots and belt.
FACES.update(mantle=10, hat=9, tunic=10, skirt=10, hose=8, hand=6)


def neckline(m, j):
    """Open the cloak at the throat, with the collar anchored to the torso."""
    origin = (j['shL']+j['shR'])*.5
    spine = unit(origin-(j['hiL']+j['hiR'])*.5)
    front = unit(np.cross(spine, j['shR']-j['shL']))
    side = np.cross(front, spine)
    center, gaze, up = m.hq
    # Leave the head close to its fitted position when rolling or being carried.
    lift = np.clip((up[2]-.45)*2, 0, 1)*np.clip(spine[2]*1.25,0,1)
    center = center + lift*(1.65*up-.52*front)
    angle = .087*lift
    gaze, up = gaze*cos(angle)+up*sin(angle), up*cos(angle)-gaze*sin(angle)
    m.hq = center, gaze, up

    def at(x,y,z):
        return origin + side*x + front*y + spine*z

    # Pull the upper rows into a V. Keep the strap against the same cloth.
    ids = sorted({i for f, mat in zip(m.f,m.m) if mat in ('tunic','mantle','band2') for i in f})
    pts = np.asarray(m.v)[ids]
    x,y,z = ((pts-origin) @ np.array([side,front,spine]).T).T
    depth = np.clip((z+2)/6,0,1)*np.clip(1-abs(x)/8,0,1)
    drop = depth*(1.8+2.25*np.clip(y/3,0,1))
    for i,v in zip(ids, pts-drop[:,None]*spine):
        m.v[i] = v

    # Broad at the clavicles, narrow behind the jaw, turning into the skull.
    base = at(0,1.35,1.25)
    end = center - up*2.25 - gaze*.45
    rings = []
    for t,w,d in [(0,3.1,2.85),(.2,2.52,2.33),(.45,1.99,1.95),
                  (.72,1.82,1.82),(1,2.07,2.02)]:
        p = lerp(base,end,t) - front*.32*sin(t*np.pi)
        rings.append((p, side*w, unit(lerp(front,gaze,t*.45))*d))
    m.loft('throat',fine(rings,3),14,dark=lambda t,a:.52*t*t)
    for sign in (-1,1):
        collar = [at(sign*x,y,z) for x,y,z in
                  ((2.35,-1,3.65),(2.75,1.5,3.85),(2.22,3.16,2.68),
                   (1.35,4.05,1.27),(0,4.78,-.08))]
        m.tube('linen',curve(collar,3),[.12,.31,.43,.55,.63,.64,.6,.52,.47,.4,.33,.24,.08],8)
        seam = [at(sign*x,y,z) for x,y,z in
                ((3,-1,3.62),(3.53,1.44,3.27),(3.33,3.17,2.27),
                 (2.35,4.06,.85),(.45,4.95,-.32))]
        m.tube('fold',curve(seam,3),.57,8)
    sculpt_face(m)


def sculpt_face(m):
    center, front, up = m.hq
    side = unit(np.cross(front, up))
    axes = (side, front, up)

    def at(x, y, z):
        return center + x*side + y*front + z*up

    def profile(material, rows):
        m.loft(material, [(at(0, y, z), side*w, front*d)
                          for z, y, w, d in rows], 20)

    # Broad chin and high cheekbones, with a recess at eye level.
    profile('complexion', [
        (-4.65, 1.85, .92, .88), (-4.28, 1.35, 1.62, 1.83),
        (-3.46, .78, 2.17, 2.38), (-2.45, .53, 2.46, 2.76),
        (-1.28, .30, 2.86, 3.02), (-.68, .18, 2.94, 3.13),
        (.14, .14, 2.83, 2.95), (.94, .08, 2.91, 3.22),
        (2.48, -.14, 2.78, 3.25)])
    profile('bridge', [(-1.69, 3.24, .54, .41), (-1.34, 3.62, .64, .74),
                       (-.9, 3.54, .46, .64), (.66, 2.98, .34, .41)])
    profile('hair', [(-3.9, -2.06, 1.98, 1.24), (-2.5, -1.93, 2.85, 2.13),
                     (.35, -1.22, 3.08, 2.77), (2.4, -.65, 2.97, 3.03)])
    for q in (-1, 1):
        def line(mat, points, radii):
            m.tube(mat, [at(q*x, y, z) for x,y,z in points], radii, 8)

        # Light at the outer corner separates the pupil from the brow at 2x.
        m.oval('sclera', at(q*1.23, 2.83, -.23), axes, (.74,.39,.36), 10, 4)
        m.oval('eye', at(q*1.12, 3.16, -.19), axes, (.34,.22,.38), 8, 4)
        # Carved upper lid, a warm plane beneath the eye and a temple curl.
        line('hair', [(.54,3.11,-.12),(1.21,3.24,.13),(1.91,2.57,-.09)],
             [.06,.15,.085])
        m.oval('cheek', at(q*1.68,2.53,-1.04), axes, (.71,.42,.43), 8, 4)
        line('lock', [(1.74,2.27,1.88),(2.52,1.86,1.06),(2.45,1.77,.05),
                      (2.11,2.08,-.36)], [.41,.46,.27,.035])
        line('lock', [(2.56,-1.64,-1.85),(2.94,-2.81,-2.98),
                      (2.64,-4.21,-3.82),(2.26,-5.17,-3.4)], [.49,.69,.38,.045])
        lift = .32 if q > 0 else 0
        line('hair', [(.39,3.32,.47),(1.28,3.05,.82+lift),(2.34,2.08,.51)],
             [.23,.37,.12])
        m.oval('complexion', at(q*2.98,.22,-.68), axes, (.51,.69,1.04), 10, 5)
        line('hair', [(2.29,1.48,2),(2.91,1.04,.66),(2.74,1.23,-1.41)],
             [.68,.64,.13])
        line('hair', [(2.64,-.55,1),(2.84,-1.52,-1.65),(2.55,-3.04,-3.31),
                      (3.22,-4.38,-3.05)], [.68,1.05,.78,.08])
        line('lock', [(2.85,.32,1.59),(3.26,-1.43,.02),(3.2,-2.64,-1.18),
                      (3.51,-3.67,-.95)], [.19,.46,.4,.05])
        # The raised corner carries the smile even when the mouth is two pixels wide.
        line('smile', [(0,3.35,-2.64),(.8,3.17,-2.54),(1.58,2.62,-2.32+lift)],
             [.17,.2,.11])


def cap(mesh):
    center, front, up = mesh.hq
    side = unit(np.cross(front, up))

    def at(x, y, z):
        return center + side*x + front*y + up*z

    # Low teardrop crown. The fold rises behind the ear and flattens at the beak.
    mesh.loft('hat', [(at(0, y, z), side*w, front*d) for y,z,w,d in (
        (0,1.65,3.3,3.8), (0,3,3.15,3.65), (-.4,4.2,2.45,3),
        (-.7,4.75,1.4,2.2), (-.9,4.95,.3,1.5))], 24)
    segments = 48
    edge = []
    for j in range(segments+1):
        angle = j*tau/segments
        f = cos(angle)
        edge.append(at(3.95*sin(angle)*(1-.52*max(f,0)**3),
                       f*(4.35+1.35*max(f,0)**5), 2.85-1.25*f+.6*max(-f,0)**4))
    for j in range(segments):
        a, b = j*tau/segments, (j+1)*tau/segments
        for t0,t1 in ((0,.5),(.5,1)):
            start = len(mesh.v)
            for angle,end,t in ((a,j,t0),(b,j+1,t0),(b,j+1,t1),(a,j,t1)):
                root = at(3*sin(angle),3.45*cos(angle),1.45)
                mesh.v.append(lerp(root,edge[end],t) - up*(.9*t*(1-t)))
                mesh.t.append((sin(angle),cos(angle),t))
                mesh.d.append(0)
                mesh.w.append(.25)
            mesh.f.append(tuple(range(start,start+4)))
            mesh.m.append('brim')
    mesh.tube('gold', edge, .18, 6)
    plume = curve([at(3.45,0,2.6), at(3.8,-2.3,5.4), at(4,-5,6.5), at(4,-7.5,6.25)],4)
    mesh.tube('feather',plume,[(.18+1.06*sin(i*np.pi/12),.46) for i in range(13)],10,up=side)
    mesh.oval('gold',plume[0],(side,front,up),(.68,.75,.75),10,4)


def cloak(m, j):
    shoulder = (j['shL']+j['shR'])/2
    hip = (j['hiL']+j['hiR'])/2
    up = unit(shoulder-hip)
    front = unit(np.cross(up,j['shR']-j['shL']))
    side = np.cross(front,up)
    # Follow the stride without a frame clock, so the loops and mirrored turns meet.
    stride = np.clip((j['knR']-j['knL']).dot(front)/20,-1,1)
    upright = np.clip(up[2],0,1)
    m.oval('gold',shoulder+front*5.05-up*.56,(side,front,up),(1.18,.56,1.18),12,5)
    # Embroidered branches run out from the clasp toward each shoulder.
    for sign in (-1,1):
        path = [shoulder + side*sign*x + front*y + up*z for x,y,z in
                ((.8,5,-.6),(3,4.75,-.98),(5.6,4,-.62),(8,2.7,.27))]
        m.tube('gold',path,.41,6)
        for p in path[1:3]:
            m.oval('gold',p+up*.65,(side,front,up),(.55,.43,.91),8,4)
        # Raised folds radiate from the throat to the shoulder seam.
        for i in range(2):
            ridge = [shoulder + sign*side*x + front*(y+.22*i) + up*(z-1.43*i)
                     for x,y,z in ((2.2,4.25,1.01),(4.1,4.14,.19),
                                   (6.1,3.3,-.74),(8.22,2.01,-1.11))]
            m.tube('fold', ridge, [.09,.43,.36,.06], 7)
    # A compact pleated travelling cloak. Turn the hem in on low poses.
    rings = []
    for t,w,depth in [(0,5,2.6),(.14,8.4,3.8),(.38,7.6,4.1),(.69,7.2,4.4),(.94,7.7,4.65),(1,7.8,4.8)]:
        p = shoulder + up*(2.6-t*(18+10*upright)) - front*(depth+t*t*abs(stride)*.55)
        p += side*(1.7*stride*t*t)
        rings.append((p,side*w,front*(1.35+.32*t)))
    # The back seam carries the oak device below the quiver.
    def stitch(t, x):
        p, w, d = rings[t]
        return p + side*x - d*1.09
    m.tube('gold',[stitch(i,0) for i in (2,3,4)],.32,6)
    for t in (.25,.75):
        p = lerp(stitch(3,0),stitch(2,0),t)
        for sign in (-1,1):
            v = side*sign*1.9 + up*1.55
            m.tube('gold',[p,p+v*.6,p+v],[.21,.72,.16],8)
    # Curve the shoulder transition and form pleats along the grain.
    rings = fine(rings, 3)
    start = len(m.f)
    sides = m.loft('cape',rings,48,shape=lambda i,a:1+(.055+.105*i/15)*sin(7*a+i/12)+.035*sin(14*a-i/9))
    panels = (len(rings)-1)*sides
    for i in range(panels):
        row, k = divmod(i,sides)
        a = tau*(k+.5)/sides
        if row >= 12 or (row >= 6 and sin(a)>-.38):
            m.m[start+i]='lining'
    m.m[start+panels:] = ['lining']*(len(m.m)-start-panels)


def build(j, density=2):
    from model_sword import add_arrow
    from add_bow import add_bow, add_purse
    m = body(j, face=lambda mesh: neckline(mesh, j), density=density)
    # Replace the old headwear and separate linen undersleeves from the hose.
    keep = []
    arms = False
    for face,mat in zip(m.f,m.m):
        if mat in ('hat','brim','band','feather','skin'):
            continue
        if mat=='band2':
            arms=True
        if arms and mat in ('hose','skirt'):
            mat='linen'
        keep.append((face,mat))
    m.f,m.m = map(list,zip(*keep))
    cap(m)
    cloak(m,j)
    add_arrow(m,j)
    add_bow(m,j)
    add_purse(m,j)
    return m


figure = build
