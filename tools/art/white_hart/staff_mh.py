"""The quarterstaff fighter, with a broad HM08 jaw and a short grizzled beard."""
from pathlib import Path
import numpy as np
from forester_staff import StaffFighter, fitted, joints as fitted_joints, unit, sin, cos

allow_margin=True
with np.load(Path(__file__).with_name('stuteley_head.npz')) as data:
    points,faces=data['points'],data['faces']
x,y,z=points.T.copy()
# Compress the hidden crown to keep it inside the raised hood seam.
crown=np.clip((z-1.42)/2.32,0,1)
points[:,2]-=.72*crown
points[:,1]-=.84*crown
# Fill out the jaw and temples without moving the eyes.
points[:,0]*=1+.16*np.clip((-z-.4)/2.1,0,1)-.16*np.clip((abs(x)-2.51)/.75,0,1)
points[:,1]+=.18*np.exp(-((abs(x)-1.6)/.8)**2-((z+1.55)/.75)**2)*np.clip(y-1,0,1)
points[:,2]+=.24*np.clip((-z-1.5)/2.8,0,1)


def raw_joints(z,key):
    j=fitted_joints(z,key)
    # A level gaze and a centred neck through rest, guard and stride.
    if key.startswith(('0_','3_','6_','10_')) or np.array_equal(z[key],z['3_0'],equal_nan=True):
        shoulder=(j['shL']+j['shR'])*.5
        up=unit(shoulder-(j['hiL']+j['hiR'])*.5)
        forward=unit(np.cross(up,j['shR']-j['shL']))
        depth=(j['head']-shoulder)@forward
        j['head']=j['head']-forward*(depth-.7)*.88-up*.54
        gaze=unit(j['face'])
        j['face']=unit(gaze-up*(gaze@up-.06)*.9)
    return j


def stride(z, phase):
    # 22 timed samples, including both holds. Smooth the periodic motion in 3D.
    poses=[raw_joints(z,'6_'+str(i)) for i in range(22)]
    names=list(poses[0])
    track=np.array([[j[n] for n in names] for j in poses])
    # Both ends look identical. Give them consistent identities before filtering.
    for row in track:
        a,b=names.index("bowU"),names.index("bowD")
        if row[a,0]<row[b,0]: row[[a,b]]=row[[b,a]]
    modes=np.fft.rfft(track,axis=0)/len(track)
    length=np.median(np.linalg.norm(track[:,names.index('bowU')]-track[:,names.index('bowD')],axis=1))

    weights=np.array([1.,2.,2.,1.4,.75,.24])*np.exp(2j*np.pi*phase*np.arange(6))
    j=dict(zip(names,np.einsum('i,ijk->jk',weights,modes[:6]).real))
    d=j['bowU']-j['bowD']; mid=(j['bowU']+j['bowD'])/2
    d/=np.linalg.norm(d)
    j['bowU'],j['bowD']=mid+d*length/2,mid-d*length/2
    for k in ('haL','haR'):
        j[k]=mid+d*((j[k]-mid)@d)
    return j


def joints(z, key):
    # Walk frame zero also closes the transition into walking (5_2).
    if key == '5_2':
        return stride(z, 0.)
    if key.startswith('6_'):
        i = int(key[2:])
        # Each held pair has one shared bank image. Sample its midpoint.
        return stride(z, (6.5 if i in (6, 7) else 16.5 if i in (16, 17) else i) / 22)
    return raw_joints(z, key)


class Woodsman(StaffFighter):
    def draw_face(self,p,ax):
        start=len(self.v)
        self.v.extend(p(0,.56,.17)+points@ax)
        self.t.extend(points)
        self.f.extend(map(tuple,start+faces))
        self.m.extend(['portrait']*len(faces))
        self.w.extend([.04]*len(points))
        self.d.extend([0.]*len(points))
        self.line=.025
        for q in (-1,1):
            for mat,a,b,h,r in [
                ('sclera',1.15,3.03,.15,(.58,.55,.51)),
                ('iris',1.12,3.562,.15,(.27,.053,.25)),
                ('eye',1.12,3.604,.15,(.16,.04,.17)),
                ('white',1.12+q*.08,3.64,.22,(.045,.026,.05))]:
                self.oval(mat,p(q*a,b,h),ax,r,18,10)
            self.tube('brow',[p(q*a,b,h) for a,b,h in
                     [(.31,3.98,.56),(.94,3.94,.85+.065*q),(1.53,3.79,.94),
                      (2.17,3.32,.68)]],[.055,.199,.158,.018],12)
        for i in range(7):
            a=(i-3)*.52
            b=3.82-.17*a*a
            self.tube('hair',[p(a-.6,b-.9,3.15),p(a-.32,b-.31,2.73),
                      p(a,b-.04,2.47),p(a+.41,b,2.14+.27*sin(i)),
                      p(a+.58,b+.07,1.64+.35*sin(1.6*i))],
                      [.1,.34,.39,.24,.012],12)
        self.line=.08

    def draw_beard(self,j,z):
        f=unit(j['face'])
        r=unit(np.cross(f,z))
        up=np.cross(r,f)
        def p(x,y,h):
            return j['head']+r*x+f*y+up*h
        self.line=.025
        self.oval('mouth',p(0,3.75,-2.27),(r,f,up),(1.04,.32,.17),24,10)
        self.oval('beard',p(0,1.92,-3.03),(r,f,up),(2.33,1.95,1.47),28,14)
        for s in (-1,1):
            self.tube('beard',[p(s*a,b,h) for a,b,h in
                      [(2.63,1.96,.23),(2.49,2.14,-1.46),(2.14,2.43,-2.58),
                       (1.63,2.94,-3.42)]],[.117,.47,.54,.44],12)
            self.tube('beard',[p(s*a,b,h) for a,b,h in
                      [(-.07,4.12,-1.74),(.59,4.09,-1.81),(1.24,3.81,-1.98),
                       (1.86,3.27,-2.31),(2.06,2.94,-2.55)]],
                      [.15,.32,.33,.22,.032],12)
        for i in range(-7,8):
            a=i*.288
            b=3.94-.235*a*a
            self.tube('whisker' if i in (-6,-3,2,4) else 'beard',
                      [p(a,b,-2.53+.13*sin(2*i)),p(a+.1,b+.08,-3.07),
                       p(a*.95,b-.14,-3.91+.16*a*a),p(a*.77+.14,b-.6,-4.56+.21*a*a+.14*cos(i*2))],
                      [.154,.29,.265,.018],9)


def build(j):
    return fitted(j,Woodsman)


figure=build
