"""Colours: three tones a material (shade, body, light), measured from the sprites. VAR[v] is the table of the colouring Soldier A0v; one geometry gives all six.
colours.json: A00, corrected until the bake equals the sprite; measures.json: tones of every colouring under the same labels; the others follow from their ratio."""
import json;from pathlib import Path
D=Path(__file__).parent;C=json.load(open(D/'colours.json'));_m=json.load(open(D/'measures.json'))
FIX=('skin','hand','eye','lip','belt','garter','brass','grip','guard','blade','guard','strap','sole')   # the same in all six
def table(v):
    o={}
    for n,c in C.items():
        k={'plate':'helm','hood':'mail','lione':'lion'}.get(n,n);a,b=_m['0'].get(k),_m[str(v)].get(k)
        if v==0 or n in FIX or not a: o[n]=c;continue
        if n in('lion','lione'): o[n]=[[min(255.,x*.8) for x in r] for r in b[0]];continue   # A00's is set by hand, a little bluer than measured
        o[n]=[[min(255.,max(0.,x*(q+6)/(p+6)-(6 if q<12 else 0))) for x,p,q in zip(t,s,r)] for t,s,r in zip(c,a[0],b[0])]
    if v: b=o['tab'][1];k=min(1.4,255/max(b)) if max(b)>60 else 1.15;o['tab']=[o['tab'][0],b,[x*k for x in b]]   # the coloured coats keep their full colour in the light, only A00's bleaches
    if v in(3,4):
        for n in('helm','plate'): o[n][1]=[min(255,x*1.14) for x in o[n][1]]   # their dark helmets shine as much
    if v==4: o['tab']=[[0,0,0],[7,7,7],[17,16,16]];o['stripe']=[[0,0,0],[8,7,6],[20,17,14]];o['shield']=[[0,0,0],[5,5,5],[12,12,11]];o['lion']=[[20,19,16],[44,42,36],[66,63,54]];o['lione']=[[60,57,49],[96,92,80],[118,113,100]]   # black, the lion mostly an outline
    return o
VAR=[table(v) for v in range(6)]
ROUGH={'mail':.5,'hood':.5,'shoe':.55,'helm':.36,'plate':.36,'blade':.35,'brass':.35,'belt':.6,'skin':.55,'hand':.6,'eye':.15,'scab':.6}
SPEC={'mail':.35,'hood':.35,'helm':.6,'plate':.6}
AO={'skin':.5,'hand':.6,'eye':0,'lip':0,'blade':.3,'shield':.35,'helm':.7,'plate':.6}
