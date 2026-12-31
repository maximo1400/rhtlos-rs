"""Weld yellow, acorn leather and russet wool."""
from hart_colors import C, KIND, palette, shade
import stuteley_palette

for name, ramp in stuteley_palette.C.items():
    C.setdefault(name,ramp)
KIND.update(stuteley_palette.KIND)
palette('sleeve hose','482028','ce8819','ffdd58')
palette('skirt ochre back','361728','89421e','e29a37')
palette('stripe trim belt sole crease','180f20','452125','8d4928')
palette('cape hood','271328','79311d','d66a24')
palette('band cuff boot pouch shoe leather','1c1122','66331f','be7333')
palette('hair beard','301526','74261b','db6224')
palette('lock','551a1c','ae411b','ff9836')
palette('metal beltmetal','232038','818498','fff5cd')
palette('eye brow','110d16','331721','5e2722')
palette('wood','361423','9c4820','ffc969')
palette('lace','79421a','e29e42','fff2a3')
KIND.update(beltmetal='blade', brow='hair')
