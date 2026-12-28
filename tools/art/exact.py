"""exact.py FOLDER [KEY]: does the shared painter still give the picture in out3? mean difference, 0 = identical"""
import sys,importlib.util;from pathlib import Path
H=Path(__file__).resolve().parent;F=Path(sys.argv[1]).resolve();k=(sys.argv[2:] or ['0_0'])[0];sys.argv=['paint.py',str(F),'x']
import numpy as np;from PIL import Image
s=importlib.util.spec_from_file_location('p',H/'paint.py');m=importlib.util.module_from_spec(s);s.loader.exec_module(m)
o=F/'tmp_same.png';m.paint(k,o,m.room(k));a,b=[np.asarray(Image.open(p)).astype(int) for p in(o,F/'out3'/f'{k}.png')];o.unlink();print(F.name,a.shape==b.shape and abs(a-b).mean())
