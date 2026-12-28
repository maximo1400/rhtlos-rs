from pathlib import Path
import numpy as np,json
D=Path(__file__).parent;seq=json.loads((D/'seq.json').read_text());z=dict(np.load(D/'poses.npz'))
for f in [] if __import__("os").getenv("NOARMS") else (D/'arms').glob('*.npz'):
 q=np.load(f)
 if q['new']<q['old']-.005:z[seq[f.stem]]=q['pose']
for key,v in seq.items():z[key]=z[v]
np.savez(D/'poses.npz',**z)
