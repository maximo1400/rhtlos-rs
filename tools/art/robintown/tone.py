"""tone.py [A_K ..] : mean colour and spread, original against ours, over all sides"""
import sys;sys.path[:0]=['/home/max/.cache/robinhood-rs/remake/people'];K=sys.argv[1:];sys.argv=['x','/home/max/.cache/robinhood-rs/remake/robintown']
from judge import *
for key in K:
    a,k=map(int,key.split('_'));im=Image.open(D/'out3'/f'{key}.png');U=im.width//4;p=(U//4-110)//2;A_=[];B_=[]
    for d in range(16):
        t=np.asarray(im.crop((d%4*U,d//4*U,(d%4+1)*U,(d//4+1)*U))).astype(float).reshape(U//4,4,U//4,4,4);al=t[...,3:]/255;A=al.mean((1,3));c=((t[...,:3]*al).mean((1,3))/np.maximum(A,1e-3))[p:p+110,p:p+110];m=A[p:p+110,p:p+110,0]>=.45;o=org(byid[a][d]['frames'][k]);A_.append(o[o[...,3]>0][:,:3]);B_.append(c[m])
    A_,B_=np.concatenate(A_),np.concatenate(B_);q=lambda v:np.percentile(v.mean(1),[5,25,50,75,95]).round(0).astype(int).tolist();print(key,'orig',A_.mean(0).round(0),q(A_),'ours',B_.mean(0).round(0),q(B_))
