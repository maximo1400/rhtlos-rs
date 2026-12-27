"""tint.py : after paint.py calibrate. The gown's middle is lilac; its measured colours also caught white pixels beside it, so they get their tint back"""
import numpy as np;from pathlib import Path
f=Path(__file__).parent/'tones.npz';z=dict(np.load(f));c=z['lilac_c'];g=c@[.3,.59,.11];z['lilac_c']=np.stack([g*1.0,g*.935,g*1.06],1).clip(0,250);np.savez(f,**z)
