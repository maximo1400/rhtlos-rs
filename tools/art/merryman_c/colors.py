from pathlib import Path
kind=Path(__file__).parent.name[-1]
rgb=dict(hood='b45407',mantle='ae4905',tab='375350',belt='58320d',skin='dc9452',hand='f4bd73',eye='241207',shoe='be8336',hose='32554b',sleeve='31534c',wood='ac6226',case='684225',feather='e7d1a8',string='70401e',helm='b6ac89',brass='c68c3c',hair='42230b',tie='532453',shield='573b1b',boss='9d7b4e',stripe='ae6909')
if kind=='b':rgb.update(hood='606c09',mantle='c36104',tab='178e65',sleeve='1d8262',shoe='89531d',hose='b08527')
if kind=='c':rgb.update(mantle='99ae07',tab='704311',sleeve='234738',hose='214839',shoe='704616',wood='e4b877')
C={n:[[min(255,v*k) for v in bytes.fromhex(c)] for k in (.22,1,1.67)] for n,c in rgb.items()}
KIND=dict(hand='skin',shoe='leather',wood='leather',case='leather',feather='print',string='blade',shield='leather',boss='metal',helm='metal',stripe='print',hair='hair',tie='print')
C['band']=C['belt']
KIND.update(band='leather',wood='print')

KIND.update(mantle='leather',hood='leather',rim='leather',collar='leather',edge='leather',band='metal',tab='leather')
for n,h in dict(mantle='599107',hood='457308',rim='314406',collar='181e0b',edge='ad580e',band='726d60',tab='686717',wood='d8b477',belt='3b210b',shoe='8c5621').items():
 C[n]=[[min(255,v*k) for v in bytes.fromhex(h)] for k in (.21,1,1.55)]
