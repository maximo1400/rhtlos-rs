def colors(s):return [tuple(bytes.fromhex(x)) for x in s.split()]
C={k:colors(v) for k,v in dict(hose='090a03 393d18 727344',boot='120b00 473010 875829',tunic='101100 475126 849153',sleeve='100e00 373912 727139',belt='090400 281801 603904',cuff='180800 60340b 925525',mantle='1b0b00 713709 ae7125',skin='62300c d89d61 fff4c8',hand='522708 c08647 ffe7aa',hair='281709 896849 bc986c',eye='110905 211209 351908',lip='361300 6a3413 834727').items()}
KIND=dict(hand='skin',boot='leather',belt='leather',cuff='leather',hair='fairhair')
KIND.update(sleeve='cloth',mantle='cloth',hair='fairhair')
