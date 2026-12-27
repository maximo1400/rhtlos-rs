"""unique.py FOLDER: the ANIM_FRAME keys that show distinct pictures"""
import sys,io,contextlib;from pathlib import Path
D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D)];import numpy as np
with contextlib.redirect_stdout(io.StringIO()):from look import byid
z=np.load(D/'poses.npz');have=set(z.files);seen=set();out=[]
for a,gs in byid.items():
    n=min(16,len(gs))
    for k in range(min(len(g['frames']) for g in gs[:n])):
        key=f'{a}_{k}';new={gs[d]['frames'][k][0] for d in range(n)}-seen
        if key in have and new:seen|=new;out.append(key)
print(*out)
