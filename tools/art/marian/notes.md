Marian, for people/paint.py. Order: fitall.sh (poses, res/), run.sh finish.py (poses.npz), prep.sh (tones + lilac tint), people/all.sh marian.
What paint.py lacks for her:
- The far side of a cloth goes nearly black in the original in directions 10-14. The painter's shade is even; model.py paints it on the cloak's columns instead (only while it hangs).
- calibrate accepts any pixel of similar hue, so white leaks into lilac, skin and hands: hands, shoes and lining are 'flat', tint.py corrects lilac.
- The original's cloth has one-pixel grain on hood and cloak; the painter's is smoother.
