from pathlib import Path
kind=Path(__file__).parent.name[-1]
rgb=dict(hood='b45407',mantle='ae4905',tab='375350',belt='58320d',skin='dc9452',hand='f4bd73',eye='241207',shoe='be8336',hose='32554b',sleeve='31534c',wood='ac6226',case='684225',feather='e7d1a8',string='70401e',helm='b6ac89',brass='c68c3c',hair='42230b',tie='532453',shield='573b1b',boss='9d7b4e',stripe='ae6909')
if kind=='b':rgb.update(hood='606c09',mantle='c36104',tab='178e65',sleeve='1d8262',shoe='89531d',hose='b08527')
if kind=='c':rgb.update(mantle='99ae07',tab='704311',sleeve='234738',hose='214839',shoe='704616',wood='e4b877')
C={n:[[min(255,v*k) for v in bytes.fromhex(c)] for k in (.22,1,1.67)] for n,c in rgb.items()}
KIND=dict(hand='skin',shoe='leather',wood='leather',case='leather',feather='print',string='blade',shield='leather',boss='metal',helm='metal',stripe='print',hair='hair',tie='print')

C.update(panel=[[33,33,22],[138,138,107],[245,241,198]],ochre=[[34,23,10],[163,111,42],[231,188,110]],rim=[[83,69,38],[204,192,146],[253,248,219]],blade=[[36,29,25],[176,166,148],[253,249,239]])
KIND.update(panel='board',ochre='board',rim='metal2',blade='blade')

C['rope']=[[83,50,17],[205,148,74],[255,237,175]];KIND['rope']='print'

KIND.update(hood='leather',mantle='leather')
