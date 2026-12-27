"""tonpz.py : the calibration poses as joints, to try the figure on -> cal.npz; shape.pt -> shape.npz"""
from fk import *
from calib_frames import FR
P=torch.load(W_/'calib.pt');J=joints(P)[0];g=cloak(P,J).reshape(len(P),-1,3);A=torch.cat([J,g],1).numpy().astype(float);names=np.array(N+[f'c{i}' for i in range(NR*NC)])
np.savez(W_/'cal.npz',names=names,cam=cam.numpy(),**{'%d_%d'%f:j for f,j in zip(FR,A)})
np.savez(W_/'shape.npz',**{k:SH[k].numpy() for k in ('rw','rd','hem','tw','td','ty')});print(len(P))
