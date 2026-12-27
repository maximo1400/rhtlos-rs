from palette import colors
C={n:tuple(tuple(min(255,int(x*s)) for x in rgb) for s in (.21,.82,1.32)) for n,rgb in colors.items()}
KIND=dict(skin='skin',hand='skin',hair='hair',lock='hair',eye='flat',lip='flat',chain='metal',metal='metal',wood='blade',gold='metal2',leather='leather',belt='leather',band='leather',cuff='leather',boot='leather',red='print',orange='print',motif='print',edge='leather',rim='print')
C.update(hair=((80,39,8),(200,150,80),(252,211,136)),lock=((75,34,8),(169,105,43),(232,177,92)),red=((62,1,0),(181,5,1),(237,42,11)),rim=((85,1,0),(209,9,0),(255,47,16)),orange=((106,40,4),(232,116,26),(255,187,61)),metal=((65,51,42),(203,198,189),(255,253,243)),wood=((106,54,15),(221,164,90),(255,228,175)))
for name,mid in [('leaf',(217,116,30)),('autumn',(222,149,60)),('russet',(151,65,14)),('ochre',(192,91,18))]:
 C[name]=[tuple(int(x*s) for x in mid) for s in (.58,1,1.13)]
KIND.update(hair='skin',lock='skin',rim='flat',red='flat',orange='flat',gold='flat',edge='flat')
KIND.update(rim='board',red='board',orange='board',hair='fairhair',lock='fairhair')
