"""Material ramps in sRGB, ordered by Archer00..05."""
def ramp(rgb):
 return [[min(255,i*k) for i in rgb] for k in (.38,1,1.52)]
base=dict(skin=(204,157,110),hand=(216,169,114),helm=(145,153,148),hood=(75,72,61),mantle=(132,119,87),eye=(29,19,15),belt=(44,28,15),brass=(168,121,62),wood=(148,96,54),case=(82,51,26),feather=(225,216,187),string=(100,79,54))
def table(t,m,b):
 return {k:ramp(v) for k,v in dict(base,tab=t,mail=m,shoe=b).items()}
VAR=[table(*row) for row in [
 ((56,76,100),(148,172,196),(37,44,57)),
 ((104,45,4),(232,165,7),(105,58,16)),
 ((101,47,5),(204,107,12),(104,57,16)),
 ((68,16,2),(198,3,2),(83,41,10)),
 ((29,7,2),(40,29,12),(41,24,9)),
 ((64,74,66),(155,170,16),(45,43,45))]]
C=VAR[0]
ROUGH=dict(helm=.38,brass=.42,mail=.55,skin=.6,hand=.6)
SPEC=dict(helm=.58,mail=.22)
AO=dict(hand=.45,skin=.4,helm=.6)
for i,t in enumerate(VAR):
 for n,k in dict(mail=.98,tab=.92,shoe=.75 if not i else .88,wood=.72,case=.72,mantle=[.78,.76,.76,.52,.31,.75][i],hand=.91,hood=.66).items():
  t[n]=[[v*k for v in row] for row in t[n]]
 t['helm']=ramp([(125,134,127),(111,94,72),(113,96,72),(83,72,55),(74,66,57),(157,114,37)][i])
for t in VAR:
 t.update(ridge=ramp((224,222,200)),trim=ramp((163,132,82)),skin=ramp((233,161,89)),hand=ramp((226,163,90)),hood=ramp((119,112,91)))
for t in VAR:
 t.update(trim=ramp((197,174,124)),sash=ramp((201,180,132)))

for t in VAR:t['waist']=ramp((98,22,14))
