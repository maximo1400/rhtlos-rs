"""North Star heavy infantry, darkened mail and walnut."""
from hart_colors import C, KIND, palette, shade
from north_star import surface

palette('mantle gap','0c1025','252c59','666ca2')
palette('tab lining','11162d','304775','8a9ec4')
palette('hood mail chain hauberk','191321','675448','eccc99')
palette('helm plate steel limb ridge','181729','85817e','ffedce')
palette('brim trim brass','723216','e1942b','ffe294')
palette('star string','a06128','ffdc89','fffade')
palette('shoe belt case','1d1221','60301d','ca7939')
palette('wood','28161c','934b22','e7a35f')
palette('beard','17141a','3d2c2b','8d7761')
palette('leg','161225','493729','94703f')
palette('eye','110f16','28171b','5b321e')
KIND.update(hood='rings',mail='rings',chain='rings',hauberk='rings',
            shoe='leather',case='leather',wood='leather',star='print',
            steel='metal',brim='metal',limb='metal',trim='metal',beard='hair')
