from fast import *
from index import ids,jobs
z=np.load(D/'poses.npz');dest=D/'out2'
for key in ids.values():
 if key not in z:continue
 path=dest/(key+'.png');flag=D/'done'/key
 if not flag.exists() or key in sys.argv[1:]:
  t=time.time();j=joints(z,key);tmp=D/'tmp'/path.name
  render(j,z['cam'],tmp,30 if j['swF'][0] or key.startswith(('36_','118_','120_')) else 0);tmp.replace(path);flag.touch()
  print(key,round(time.time()-t,2),flush=True)
 for other,parent in jobs.items():
  if other!=key and parent==key:
   out=dest/(other+'.png')
   if not out.exists() or not out.samefile(path):
    link=D/'tmp'/other;link.hardlink_to(path);link.replace(out)
