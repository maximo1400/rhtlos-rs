"""White Hart Little John. Pine wool, russet curls and honey ash."""
from hart_colors import C, KIND, palette, shade
import john_palette

for name, ramp in john_palette.C.items():
    C.setdefault(name, ramp)
for name, kind in john_palette.KIND.items():
    KIND.setdefault(name, kind)

palette('tunic skirt cape', '10182b','215047','72915b')
palette('panel', '102331','295c50','94a959')
palette('lining belt sole', '100f20','35222a','905030')
palette('trim', '16202b','394f34','ac8431')
palette('sleeve', '69392e','e1ac6c','ffefbc')
palette('hose', '201526','603b2c','ae6b3c')
palette('pouch strap cuff boot', '241320','79381c','d18a3a')
palette('hair beard', '391424','a33a17','f98926')
palette('lock fringe', '5b1b18','cb5217','ffb132')
palette('brow eye', '190f1c','37191a','712b17')
palette('staff', '462121','c7772b','ffdc76')
palette('staffd', '291824','79401d','cd872d')
palette('lace', '803f21','ebab49','ffe6a0')
KIND.update(staff='leather', staffd='leather', hand='skin', lock='hair')
