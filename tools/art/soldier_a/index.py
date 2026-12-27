import numpy as np;from pathlib import Path
ids={int(i):f'{a}_{k}' for a,k,i in np.load(Path(__file__).resolve().parent.parent/'all/key.npy')}
