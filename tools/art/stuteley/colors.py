def colors(a,b,c):
 return tuple(tuple(bytes.fromhex(v)) for v in (a,b,c))
C={k:colors(*v.split()) for k,v in {
 'sleeve':'815100 ecca00 ffe62a','hose':'603000 b78b00 f4cc06','boot':'211000 623600 966300','shoe':'653400 c19100 ffda06','sole':'251002 543000 825000',
 'skirt':'401900 915700 cb8900','stripe':'240c00 532900 915300','cape':'321300 804002 ad6309','hood':'301000 582800 924906',
 'belt':'160900 3c1b00 623200','pouch':'4d2600 976500 c58e08','brass':'986019 e2b95a ffe59c',
 'hair':'3c0c00 821e00 a33a08','beard':'300e00 5b2105 7c3508','skin':'aa5226 f6ba88 ffe0b5','hand':'99532f ebb27a ffd9a8',
 'eye':'29140d 29140d 29140d','metal':'474044 a6a5a4 f4f4ec','wood':'341605 764221 a76931'
 }.items()}
C.update(sleeve=colors('542400','d5a800','ffe82c'),boot=colors('341800','986500','d8a70b'),stripe=colors('160800','4b2100','623200'),hair=colors('240800','711800','ab3600'),leaf=colors('120e00','5f6a0e','a2af2d'))
C.update(ochre=colors('3e1900','995a00','d99509'),cuff=colors('1a0700','552600','844000'),crease=colors('090300','200b00','381300'),scalp=colors('813b14','da9964','f4c68e'),lace=colors('9e5800','e0a040','ffe28f'),hair=colors('1a0300','630900','9f2000'),stripe=colors('0e0300','311400','512400'))
KIND=dict(hand='skin',scalp='skin',beard='hair',metal='blade',wood='leather',pouch='leather',boot='leather',cuff='leather',shoe='leather',sole='leather',crease='flat',lace='print',stripe='cloth',ochre='cloth',hood='cloth',cape='cloth',sleeve='cloth',hose='cloth',skirt='cloth')
KIND.update(stripe='flat',cuff='flat',sole='flat')

C.update(trim=colors('633600','bd8000','f2bd12'),beltmetal=colors('393035','847b72','b9b1a1'),scalp=colors('76320d','c9824a','e6b17e'),cape=colors('311000','6f2a00','a54a06'),hood=colors('220e00','5d2100','943901'))
KIND.update(trim='flat',beltmetal='blade',scalp='flat',cape='flat',hood='flat')

C.update(band=colors('85550b','e4b332','ffdf78'),beard=colors('331104','723209','a95b1a'),trim=colors('724107','c4911a','ffcf50'))
KIND.update(band='flat',beard='flat')

C.update(cape=colors('341b00','765000','b38510'),hood=colors('2b1400','634100','966710'),
 stripe=colors('331b00','745000','ac7b03'),ochre=colors('442000','926100','d59d06'),back=colors('331900','805100','bc8104'),
 trim=colors('653700','bc8a00','f4cf04'),hose=colors('562d00','c89900','ffe718'),shoe=colors('4b2400','b58400','f2d000'),
 scalp=colors('894215','de9655','ffce89'))
KIND.update(back='flat',ochre='flat',hose='flat',shoe='flat')

C.update(cape=colors('1b0c00','563400','91600b'),hood=colors('170900','4c2b00','854d00'),stripe=colors('1f0d00','503100','875603'),ochre=colors('371500','724600','b57e03'),back=colors('230d00','563300','956200'),shoe=colors('311500','926000','e9bb01'))

# Use the shared painter's fine grain, with the measured panel ramps retained.
KIND.update(ochre='leather',stripe='leather',back='leather',cape='leather',hood='leather')

C.update(cape=colors('220d00','643200','a05f12'),hood=colors('1c0900','572800','935208'))
