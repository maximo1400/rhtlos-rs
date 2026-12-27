rgb=dict(hood=(102,71,25),mantle=(103,71,27),tab=(108,73,28),belt=(55,34,9),skin=(224,176,114),hand=(224,176,114),eye=(43,24,8),shoe=(88,52,15),hose=(65,99,48),sleeve=(34,80,41),wood=(185,126,64),staff=(209,163,100),case=(90,58,18),feather=(226,195,144),string=(87,56,29),helm=(143,140,128),brass=(140,109,56))
C={n:[[min(255,v*k) for v in c] for k in (.33,1,1.82)] for n,c in rgb.items()}
KIND=dict(hand='skin',shoe='leather',wood='leather',case='leather',staff='print',feather='print',string='flat')
