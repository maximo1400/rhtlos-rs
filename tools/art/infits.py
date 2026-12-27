"""infits.py FOLDER: writes seq.json (which keys share a picture) and copies fits/*.npy into poses.npz, and to the keys that share them"""
import sys,json;from pathlib import Path;import io,contextlib
D=Path(sys.argv[1]).resolve();sys.path[:0]=['tools',str(D)]
import numpy as np
with contextlib.redirect_stdout(io.StringIO()):from look import byid
ids={};seq={}
for a,G in byid.items():
    for i in range(min(len(g['frames']) for g in G)):k=f'{a}_{i}';seq[k]=ids.setdefault(tuple(g['frames'][i][0] for g in G),k)
(D/'seq.json').write_text(json.dumps(seq));z=dict(np.load(D/'poses.npz'));F={f.stem:np.load(f) for f in (D/'fits').glob('*.npy')}
for k,v in seq.items():
    q=F.get(k,F.get(v))
    if q is not None:z[k]=q
np.savez(D/'poses.npz',**z);print(len(F),'fits',len(set(seq.values())),'different of',len(seq),'keys; missing',sorted(set(seq[k] for k in (D/'keys.txt').read_text().split() if k in seq and k not in z)))
