"""Build the gold mounted knight. Run from the repo root with a fresh scratch directory."""
import os
import sys
import shutil
import subprocess
import numpy as np
from mounted_review import stage, A, D

if __name__ == '__main__':
    if (D/'out3').exists() or (D/'pack').exists():
        raise SystemExit('Choose a fresh mounted knight build directory.')
    stage()
    os.environ.update(CHARACTER='Knight02.rhs', FIG_SCALE='4')
    shutil.copy(A/'soldier_b/look.py', D)
    shutil.copy(A/'pack_fig.py', D)
    sys.path.insert(0,str(D))
    from look import byid
    poses = {}
    seen = set()
    for a, groups in byid.items():
        keys = []
        for k in range(len(groups[0]['frames'])):
            ids = {g['frames'][k][0] for g in groups}
            if ids-seen:
                keys.append(k)
                seen.update(ids)
        for i,k in enumerate(keys):
            # Transition tracks share their first pose with the preceding action.
            start = int(keys[0] != 0)
            poses[f'{a}_{k}'] = [a,i+start,len(keys)+start]
    if len(seen) != 4352 or len(poses) != 272:
        raise ValueError("Unexpected Knight02 frame layout")
    np.savez(D/'poses.npz', cam=[.6,0,0], **poses)
    print(len(poses), 'poses for',len(seen),'frames',flush=True)
    subprocess.run([sys.executable,D/'paint.py',D,*poses],check=True)
    subprocess.run([sys.executable,D/'pack_fig.py',D],check=True)
