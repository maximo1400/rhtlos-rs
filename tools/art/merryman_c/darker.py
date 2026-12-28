"""after retone.py: tunic and cap as dark as the original's"""
import numpy as np;from pathlib import Path
D=Path(__file__).parent;t=dict(np.load(D/'tones.round2.npz'));t['tab_c']=t['tab_c']*[.80,.70,.62];t['hood_c']=t['hood_c']*[.80,.72,.75];np.savez(D/'tones.npz',**t)
