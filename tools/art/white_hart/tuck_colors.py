"""Russet wool, flax rope, honey oak and burnished pewter."""
from hart_colors import C, KIND, palette, shade
import tuck_palette

for name, ramp in tuck_palette.C.items():
    C.setdefault(name, ramp)
KIND.update(tuck_palette.KIND)
palette('robe habit sleeve', '2b1424','92401f','ef8b32')
palette('panel', '211124','71301c','db7028')
palette('mantle hood cloak', '1b1124','62271b','c86021')
palette('lining cuff dark', '100e1e','341822','773320')
palette('welt edging cloakhem', '502022','ba5b23','ffb74b')
palette('rope', '793a1d','e4a748','fff3ae')
palette('cross', '8a4018','ffc34b','fff1a3')
palette('hair brow', '181025','4f211c','a14a23')
palette('lock', '281424','74311d','d77426')
palette('sole leather toe', '1a1021','51251c','a85423')
palette('wood oak', '411626','a74e1c','ffaf43')
palette('metal', '222036','777581','ffedbe')
palette('eye', '120f1a','2b1618','481c1e')
palette('blush', '8a3230','ec7640','ffbf75')
KIND.update(brow='hair', blush='print', toe='leather', oak='leather')
