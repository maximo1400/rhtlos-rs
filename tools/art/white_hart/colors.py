"""Dusk palette. Indigo low values, warm breaks on the sunlit planes."""
import numpy as np
from base_colors import C, KIND

def palette(names, dark, middle, light):
    for name in names.split():
        C[name] = tuple(tuple(bytes.fromhex(c)) for c in (dark,middle,light))

palette('hat brim', '10202a','186136','88af45')
palette('tunic skirt','161c2d','475d27','a6a34a')
palette('cape mantle','10162c','204835','658344')
palette('lining feather','600e24','dc3216','ff9626')
palette('brass gold trim','7f3c14','f9ac29','ffe080')
palette('linen','50312f','d6a574','fff0be')
palette('hose','18162a','523428','976236')
palette('shaft cuff boot belt band2 leather','160f21','67331e','c87b36')
palette('skin hand','542330','de8040','ffda91')
palette('hair','130f1d','35202a','804524')
palette('throat','602731','c97146','ffd692')
palette('complexion','813d32','ec945b','ffe1a0')
palette('cheek','ab5037','f39a54','ffda90')
palette('fold','112332','326044','a1ac53')
palette('bridge','a04b34','ffaf69','ffefba')
palette('sclera','c18c67','ffe2b4','fff6da')
palette('smile','371a23','6e2924','942f20')
palette('lock','1b1426','512923','ab5934')
KIND.update(cheek='print', complexion='print', bridge='print', sclera='print')
palette('fletch','482927','d99351','ffeac1')
palette('staff bow bowhand','361c20','aa5623','ffd374')

def shade(light, normal, painted):
    # Deliberately broad steps, with a narrow warm edge on planes facing the sun.
    tone = .27 + .66*light - .19*painted
    tone += .15*np.clip(-normal[:,0]-.38,0,1)
    return .54*tone + .46*np.round(tone*4)/4
