import sys, colorsys
import numpy as np
from PIL import Image
obj = np.asarray(Image.open(sys.argv[1]).convert("RGB")).astype(np.float64)
hoy = np.asarray(Image.open(sys.argv[2]).convert("RGB")).astype(np.float64)
Z = {
 "piel":     ([(800,670,845,740),(805,760,835,830),(725,720,760,800)], [(1310,1110,1385,1300),(1310,1300,1370,1450),(1170,1260,1250,1450)]),
 "chaqueta": ([(700,400,745,475),(845,410,880,470),(690,450,705,560)], [(1080,480,1140,650),(1360,480,1430,650)]),
 "polera":   ([(775,450,820,500)], [(1215,610,1335,720)]),
 "cinturon": ([(755,512,780,520),(805,512,840,520)], [(1165,772,1240,788),(1315,772,1390,788)]),
 "falda":    ([(735,540,860,640)], [(1165,830,1385,1040)]),
 "calcetin": ([(715,850,750,870),(800,850,830,870)], [(1175,1495,1255,1540),(1305,1495,1375,1540)]),
 "botas":    ([(705,900,745,1000),(800,900,830,1000)], [(1175,1575,1260,1810),(1305,1575,1385,1810)]),
}
def med(im, cajas):
    v = np.concatenate([im[y0:y1, x0:x1].reshape(-1, 3) for x0, y0, x1, y1 in cajas])
    return np.median(v, 0)
po, ph = med(obj, Z["piel"][0]), med(hoy, Z["piel"][1])
print(f"{'zona':9s} {'objetivo':>15s} {'hoy':>15s}   {'rel obj':>18s} {'rel hoy':>18s}  ganancia")
for z, (a, b) in Z.items():
    mo, mh = med(obj, a), med(hoy, b)
    ro, rh = mo / po, mh / ph
    g = ro / rh
    ho = colorsys.rgb_to_hsv(*(mo / 255)); hh = colorsys.rgb_to_hsv(*(mh / 255))
    print(f"{z:9s} {str(mo.round().astype(int)):>15s} {str(mh.round().astype(int)):>15s}   {str(ro.round(2)):>18s} {str(rh.round(2)):>18s}  {g.round(2)}  tono {ho[0]*360:4.0f}/{hh[0]*360:4.0f} sat {ho[1]:.2f}/{hh[1]:.2f}")
