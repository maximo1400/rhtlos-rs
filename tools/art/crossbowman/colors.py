from palette import C as base
def ramp(h):
 a=list(bytes.fromhex(h))
 return [[int(c*.21) for c in a],a,[min(255,int(c*1.45)) for c in a]]
C={k:ramp(h) for k,h in base.items()}
KIND=dict(chain='rings',hauberk='rings',lining='flat',mail='cloth',mantle='print',front='print',hood='cloth',shoe='leather',hand='skin',steel='metal',ridge='metal',wood='leather',limb='leather',string='blade',trim='print',leg='cloth')
KIND.update(greave='metal',stud='metal',brim='flat',gap='flat',chain='links',hauberk='links')

KIND.update(helm='metal',brim='metal',hood='cloth',mantle='cloth',plate='metal',leg='cloth',mail='metal',gap='flat',chain='links',hauberk='links')
