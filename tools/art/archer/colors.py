import os
from palette import VAR
C=VAR[int(os.getenv('CHARACTER','Archer00.rhs')[6:8])]
KIND=dict(hood='rings',mantle='mail',tab='cloth',hand='skin',shoe='leather',wood='leather',case='leather',ridge='print',feather='print',trim='print',sash='print',string='flat')

KIND['waist']='leather'
