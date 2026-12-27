import json;from pathlib import Path
from importlib import util as U
P=Path(__file__).resolve().parent.parent;V=0;_s=U.spec_from_file_location('soldier_pal',P/'palette.py');_p=U.module_from_spec(_s);_s.loader.exec_module(_p)
C={k:[list(x) for x in t] for k,t in _p.VAR[V].items()};_m=json.load(open(P/'measures.json'))[str(V)]
for k,t in _m.items():
    if k in C and k not in('skin','hand','belt','garter'): C[k]=t[0]
_l=_p.VAR[V]['lion'][1];_t=_m['lion'][0]
if V!=4: C['lion']=[[.75*a+.1*b for a,b in zip(_t[0],_l)],[.45*a+.5*b for a,b in zip(_t[1],_l)],[.4*a+.6*b for a,b in zip(_t[2],_l)]];C['lione']=C['lion']
C['scab']=[[30,12,2],[100,58,22],[150,95,50]]
if V==4: C.update({k:_p.VAR[4][k] for k in('lione','shield','stripe')});C['lion']=[[6,6,5],[24,23,20],[46,44,38]];C['tab']=[[0,0,0],[11,10,9],[62,54,46]]
C['shback']=[[min(255,x*1.7) for x in t] for t in C['shback']]
for n in ('lion','lione') if V!=4 else (): C[n]=[C[n][0],[min(255,x*1.12) for x in C[n][1]],[min(255,x*1.28) for x in C[n][1]]]
C['skin']=[[105,60,20],[218,146,62],[246,205,140]];C['hand']=[[105,64,24],[226,164,84],[250,220,165]]
C['stripe']=[[110,104,88],[234,231,221],[252,252,250]]
KIND=dict(mail='mail',hood='mail',tab='cloth',stripe='cloth',hem='cloth',shield='print',shback='leather',shedge='metal2',lion='print',lione='print',belt='flat',garter='leather',shoe='mail',sole='flat',hand='skin',scab='leather',strap='leather',grip='leather',guard='metal2')
