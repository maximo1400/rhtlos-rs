"""White Hart Marian. Madder velvet, warm linen and gold embroidery."""
from hart_colors import C, KIND, palette, shade
from marian_palette import C as base

for name, ramp in base.items():
    C.setdefault(name, ramp)
palette('cloak hood', '190f25','731635','d13439')
palette('lining','4c1229','b02a26','ff7429')
palette('inside slit','120f20','36162b','752538')
palette('gown','39172b','982334','e54b36')
palette('lilac linen','705047','dfb985','fff1c8')
palette('trim guard','77331e','ec9c32','ffe899')
palette('sash strap arm shoe','180f23','532734','995339')
palette('hair','0b0d1c','22182a','623036')
palette('lock','1a1124','502535','ac563b')
palette('skin hand','823831','e58c56','ffe2a2')
palette('lip','501427','a62631','f95742')
palette('phial','0e303b','228d90','a8fee5')
KIND.update(skin='print',lip='print',gold='print',trim='print',lock='hair')
