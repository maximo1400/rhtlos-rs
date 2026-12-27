"""same.py ANIM : each frame and the first frame (of 0-12) that has the same pose"""
import sys;from pathlib import Path;import numpy as np
z=np.load(Path(__file__).parent/'poses.npz');seen={}
for a in [*range(13),134]:
    for k in range(99):
        n=f'{a}_{k}'
        if n not in z.files: break
        f=seen.setdefault(np.nan_to_num(z[n]).tobytes(),f'{a}:{k}')
        if a==int(sys.argv[1]): print(f'{a}:{k}',f)
