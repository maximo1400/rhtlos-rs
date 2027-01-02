"""Blue company officer, Officier B00."""
import numpy as np
from base_officer import Mesh, up, build as fitted, unit, joints as fitted_joints

allow_margin = True


def joints(z,job):
    pose=fitted_joints(z,job)
    if job=='36_1':
        # Flex the trailing boot and bend the knee over the ledge.
        foot=pose['toR']-pose['anR']
        shin=pose['anR']-pose['knR']
        pose['anR']=pose['knR']+unit(np.array([shin[0],-10.,-9.]))*np.linalg.norm(shin)
        pose['toR']=pose['anR']+unit(np.array([foot[0],foot[1],1.]))*np.linalg.norm(foot)
    pose['knockdown']=job.split('_')[0] in ('44','48','49')
    return pose


class Captain(Mesh):
    def grid(self,P,mat,dark=0.,closed=False,caps=(0,0),rest=None,line=None):
        if mat in ('plate','greave','boot','glove','sleeve','cuff','scab','collar') or (mat=='skin' and len(P)<10):
            P=up(P,3)
            if callable(dark):
                original=dark
                dark=lambda i,j:original(i//3,j)
        start=len(self.v)
        super().grid(P,mat,dark,closed,caps,rest,line)
        rows,cols=np.shape(P)[:2]
        if mat in ('skirt','hem','mail'):
            # A fixed number of links around each section keeps the seam closed.
            count = (14 if cols==11 else 32) if mat=='mail' else (12 if mat=='hem' else 34)
            height = np.mean(np.linalg.norm(np.diff(P,axis=0),axis=-1),axis=1)
            for i,h in enumerate(np.linspace(0,11,rows) if mat=="skirt" else np.r_[0,np.cumsum(height)]):
                for j in range(cols):
                    self.t[start+i*cols+j]=(j*count/(cols if closed else cols-1),0,h)

    def tube(self,mat,pts,rad,sides=6,*args,**kw):
        if mat=='hem':
            mat=lambda i,j:'hem' if i==1 else 'brass'
        super().tube(mat,pts,rad,4 if mat=='blade' else sides*5,*args,**kw)

    def oval(self,mat,p,ax,r,sides=8,n=6):
        super().oval(mat,p,ax,r,sides*5,n*3)


def head_pose(J):
    # Use the same orthonormal frame as the collar, even while horizontal.
    c=J['chest']
    right=unit(J['shR']-J['shL'])
    front=unit(np.cross(J['neck']-c,right))
    spine=np.cross(right,front)
    head=c+8.44*spine+.42*front
    look=unit(J['hdf']-J['head'])
    yaw=np.clip(np.arctan2(look@right,look@front),-1.18,1.18)
    # Keep the chin tucked through impact. The fitted eye direction flips
    # as the face passes through vertical, so follow the chest on that track.
    if J.get('knockdown'):
        yaw=0.
        pitch=-.11
    else:
        pitch=.8*np.clip(-front[2],0.,.46)
    facing=np.cos(yaw)*front+np.sin(yaw)*right
    return head,head+np.cos(pitch)*facing+np.sin(pitch)*spine,head+spine


def build(J, head_builder=None):
    J=J.copy()
    J['head'],J['hdf'],J['hdu']=head_pose(J)
    m=fitted(J,Captain,head_builder)
    c,x,y,z=m.torso
    m.line=.1
    m.tube('collar',[c+z*h+y*.44 for h in (1.7,2.2,3.8,4.)],
           [(4.95,3.75),(4.08,3.5),(2.87,2.9),(2.81,2.81)],12,y)
    p=c+z*1.82+y*4.28
    for axis,side in [(x,z),(z,x)]:
        m.tube('star',[p+axis*t*1.68-y*t*.81*(axis is z) for t in (-1,0,1)],
               [.04,.48,.04],5,side)
    return m


figure=build
