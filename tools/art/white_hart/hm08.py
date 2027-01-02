"""Read CC0 MakeHuman HM08 core data and subdivide the head in source units."""
from collections import defaultdict
from pathlib import Path
import numpy as np


def smooth_mesh(p,f):
    """One Catmull-Clark step, keeping the cut boundary fixed."""
    e=np.stack([f,np.roll(f,-1,axis=1)],axis=-1).reshape(-1,2)
    edges,inv,count=np.unique(np.sort(e,axis=1),axis=0,return_inverse=True,return_counts=True)
    inv=inv.flatten()
    centres=p[f].mean(1)
    mid=p[edges].mean(1)
    edgepoints=2*mid
    np.add.at(edgepoints,inv,np.repeat(centres,4,axis=0))
    edgepoints/=2+count[:,None]
    n=np.bincount(f.ravel())[:,None]
    s=np.zeros_like(p)
    np.add.at(s,f.ravel(),np.repeat(centres,4,axis=0)+2*mid[inv])
    verts=((n-3)*p+s/n)/n
    boundary=np.unique(edges[count==1])
    verts[boundary]=p[boundary]
    q=np.vstack((verts,edgepoints,centres))
    edgeids=inv.reshape(f.shape)+len(p)
    faces=np.stack([f,edgeids,np.broadcast_to(np.arange(len(f))[:,None]+len(p)+len(edges),f.shape),np.roll(edgeids,1,axis=1)],axis=-1).reshape(-1,4)
    return q,faces


def head_mesh(weights, subdivisions=1, height_offset=0.):
    groups=defaultdict(list)
    v=[]
    for line in Path('base.obj').read_text().splitlines():
        if line.startswith('v '): v.append(list(map(float,line.split()[1:])))
        if line.startswith('g '): group=line.split()[1]
        if line.startswith('f '): groups[group].append([int(k.split('/')[0])-1 for k in line.split()[1:]])
    v=np.array(v)
    for name,weight in weights:
        d=np.loadtxt(name+'.target')
        v[d[:,0].astype(int)] += weight*d[:,1:]
    v[:,1]+=height_offset  # Align the neck cut across base body heights.
    faces=np.array(groups['body'])
    x,h,y=v.T
    keep=h>np.interp(y,[-.6,.0,.8,1.,1.3],[7.24,7.19,7.03,6.95,6.78])
    ids,idx=np.unique(faces[keep[faces].all(1)],return_inverse=True)
    xyz=np.column_stack((x,y,h))
    # Subdivide the cut head with Catmull-Clark weights.
    p=xyz[ids]
    f=idx.reshape(-1,4)
    for _ in range(subdivisions):
        p,f=smooth_mesh(p,f)
    q=p
    # Feather the nape into the animated neck.
    x,y,h=q.T
    nape=np.clip((7.65-h)/.52,0,1)*np.clip((1.12-y)/.38,0,1)
    q[:,0]*=1-.22*nape
    q[:,1]+=(.43-y)*.32*nape
    q[:,2]-=.24*nape
    return q,f
