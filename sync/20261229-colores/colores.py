import bpy
import sys
import json
import struct
import hashlib
import tempfile
from pathlib import Path
import numpy as np

args = sys.argv[sys.argv.index("--") + 1:]
origen, destino = args[:2]
relieve = float(args[args.index("--relieve") + 1]) if "--relieve" in args else 1.0
piernas = float(args[args.index("--piernas") + 1]) if "--piernas" in args else 0.0
materiales = "--materiales" in args
TIPOS = {5126: np.float32, 5125: np.uint32, 5123: np.uint16, 5121: np.uint8}
COMP = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}
GANANCIAS = {
    "chaqueta": (0.70, 0.66, 0.63),
    "polera": (0.50, 0.50, 0.50),
    "cinturon": (0.30, 0.29, 0.28),
    "falda": (0.79, 0.82, 0.85),
    "botas": (0.94, 0.89, 0.85),
}


def leer(ruta):
    d = open(ruta, "rb").read()
    n = struct.unpack_from("<I", d, 12)[0]
    off = 20 + n
    largo = struct.unpack_from("<I", d, off)[0]
    return json.loads(d[20:off]), d[off + 8: off + 8 + largo]


def accesor(j, b, i):
    a = j["accessors"][i]
    bv = j["bufferViews"][a["bufferView"]]
    dt = np.dtype(TIPOS[a["componentType"]])
    c = COMP[a["type"]]
    ini = bv.get("byteOffset", 0) + a.get("byteOffset", 0)
    paso = bv.get("byteStride", dt.itemsize * c)
    if paso == dt.itemsize * c:
        return np.frombuffer(b, dt, a["count"] * c, ini).reshape(a["count"], c)
    crudo = np.lib.stride_tricks.as_strided(np.frombuffer(b, np.uint8, offset=ini), (a["count"], c * dt.itemsize), (paso, 1))
    return crudo.copy().view(dt)


def malla(j, b):
    p = j["meshes"][0]["primitives"][0]
    datos = {k: accesor(j, b, v) for k, v in p["attributes"].items()}
    datos["indices"] = accesor(j, b, p["indices"]).reshape(-1, 3)
    return datos


def vista(j, b, i):
    v = j["bufferViews"][i]
    return b[v.get("byteOffset", 0): v.get("byteOffset", 0) + v["byteLength"]]


def islas(I, UV, P):
    padre = np.arange(len(I))

    def raiz(i):
        while padre[i] != i:
            padre[i] = padre[padre[i]]
            i = padre[i]
        return i

    dueno = {}
    for t in range(len(I)):
        for v in I[t]:
            k = tuple(round(float(z), 5) for z in (P[v, 0], P[v, 1], P[v, 2], UV[v, 0], UV[v, 1]))
            if k in dueno:
                a, c = raiz(dueno[k]), raiz(t)
                if a != c:
                    padre[a] = c
            else:
                dueno[k] = t
    return np.array([raiz(t) for t in range(len(I))])


def rasterizar(I, UV, valores, W, H):
    out = np.full((H, W, valores.shape[1]), np.nan, np.float32)
    tri_id = np.full((H, W), -1, np.int32)
    for t in range(len(I)):
        a, b, c = I[t]
        q = UV[[a, b, c]] * np.array([W, H]) - 0.5
        x0, y0 = np.floor(q.min(0)).astype(int)
        x1, y1 = np.ceil(q.max(0)).astype(int)
        x0, y0, x1, y1 = max(x0, 0), max(y0, 0), min(x1, W - 1), min(y1, H - 1)
        if x1 < x0 or y1 < y0:
            continue
        ys, xs = np.mgrid[y0:y1 + 1, x0:x1 + 1]
        v0, v1 = q[1] - q[0], q[2] - q[0]
        den = v0[0] * v1[1] - v1[0] * v0[1]
        if abs(den) < 1e-12:
            continue
        px, py = xs - q[0, 0], ys - q[0, 1]
        l1 = (px * v1[1] - v1[0] * py) / den
        l2 = (v0[0] * py - px * v0[1]) / den
        l0 = 1 - l1 - l2
        dentro = (l0 >= -1e-4) & (l1 >= -1e-4) & (l2 >= -1e-4)
        if not dentro.any():
            continue
        val = l0[..., None] * valores[a] + l1[..., None] * valores[b] + l2[..., None] * valores[c]
        out[ys[dentro], xs[dentro]] = val[dentro]
        tri_id[ys[dentro], xs[dentro]] = t
    return out, tri_id


def suave(e0, e1, v):
    t = np.clip((v - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


def ruido(p, escala):
    q = p / escala
    i = np.floor(q)
    f = q - i
    f = f * f * (3 - 2 * f)
    total = np.zeros(q.shape[:-1])
    for o in np.ndindex(2, 2, 2):
        h = np.sin((i + o) @ np.array([12.9898, 78.233, 37.719])) * 43758.5453
        peso = np.prod(np.where(np.array(o, bool), f, 1 - f), -1)
        total += (h - np.floor(h)) * peso
    return total * 2 - 1


def extender(campo, hecho, relleno):
    H, W = hecho.shape
    hecho = hecho.copy()
    for _ in range(4):
        p = np.pad(hecho, 1)
        vecinos = np.stack([p[:-2, 1:-1], p[2:, 1:-1], p[1:-1, :-2], p[1:-1, 2:]])
        frontera = ~hecho & vecinos.any(0)
        if not frontera.any():
            break
        pc = np.pad(campo, ((1, 1), (1, 1), (0, 0)), constant_values=relleno)
        suma = np.zeros_like(campo)
        cuenta = np.zeros((H, W), np.float32)
        for dy, dx, v in ((-1, 0, vecinos[0]), (1, 0, vecinos[1]), (0, -1, vecinos[2]), (0, 1, vecinos[3])):
            suma += pc[1 + dy:1 + dy + H, 1 + dx:1 + dx + W] * v[..., None]
            cuenta += v
        campo[frontera] = suma[frontera] / cuenta[frontera][:, None]
        hecho |= frontera
    return campo


def pixeles(ruta):
    im = bpy.data.images.load(str(ruta), check_existing=False)
    W, H = im.size
    px = np.empty(W * H * 4, np.float32)
    im.pixels.foreach_get(px)
    return np.flipud(px.reshape(H, W, 4)).copy()


j, b = leer(origen)
m = malla(j, b)
P, UV = m["POSITION"].astype(np.float64), m["TEXCOORD_0"].astype(np.float64)
I = m["indices"]
material = j["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"]
vista_color = j["images"][j["textures"][material]["source"]]["bufferView"]
tmp = Path(tempfile.mkdtemp())
(tmp / "color.png").write_bytes(vista(j, b, vista_color))
px = pixeles(tmp / "color.png")
H, W = px.shape[:2]
rgb, alfa = px[..., :3], px[..., 3]
c8 = rgb * 255

isla = islas(I, UV, P)
alto, tri = rasterizar(I, UV, P[:, 1:2].astype(np.float32), W, H)
alto = alto[..., 0]
isla_tex = np.where(tri >= 0, isla[np.maximum(tri, 0)], -1)
torso = isla_tex[960, 740]

prenda = {}
for k in np.unique(isla_tex[isla_tex >= 0]):
    msk = (isla_tex == k) & (alfa > 0.5)
    if msk.sum() < 50:
        continue
    r, g, bb = np.median(c8[msk], 0)
    a0, a1 = np.nanmin(alto[msk]), np.nanmax(alto[msk])
    gris = max(r, g, bb) - min(r, g, bb) < 12 and max(r, g, bb) < 110
    if k == torso:
        prenda[k] = "polera"
    elif bb > r + 15 and bb > g + 10:
        prenda[k] = "chaqueta"
    elif a1 < 0.36:
        prenda[k] = "botas"
    elif gris and a0 > 0.97 and a1 < 1.07:
        prenda[k] = "cinturon"
    elif gris and a0 > 0.70 and a0 < 0.74 and a1 > 0.98 and a1 < 1.02:
        prenda[k] = "falda"
for nombre in GANANCIAS:
    ks = [int(k) for k, v in prenda.items() if v == nombre]
    print(f"{nombre}: {len(ks)} islas, {int(np.isin(isla_tex, ks).sum())} texeles")

piel = suave(12, 30, c8[..., 0] - c8[..., 2]) * suave(90, 130, c8[..., 0])
cafe = suave(4, 16, c8[..., 0] - c8[..., 2])
campo = np.ones((H, W, 4), np.float32)
for k, nombre in prenda.items():
    zona = isla_tex == k
    peso = cafe if nombre == "botas" else 1 - piel
    campo[zona, :3] = 1 + (np.array(GANANCIAS[nombre], np.float32) - 1) * peso[zona][:, None]
    if nombre == "chaqueta":
        campo[zona, 3] = relieve

pendiente = np.zeros((H, W, 2), np.float32)
en = np.zeros((H, W), bool)
if piernas > 0:
    cuv = UV[I].mean(1) * [W, H]
    cen = P[I].mean(1)
    sel = np.where((cuv[:, 0] > 1040) & (cuv[:, 0] < 1170) & (cen[:, 1] < 0.86) & (cen[:, 0] < 0))[0]
    mapa, tp = rasterizar(I[sel], UV, P.astype(np.float32), W, H)
    en = tp >= 0
    pos = np.nan_to_num(mapa)
    sk = j["skins"][0]
    ibm = accesor(j, b, sk["inverseBindMatrices"]).reshape(-1, 4, 4).astype(np.float64)
    hueso = {j["nodes"][n].get("name"): np.linalg.inv(ibm[k].T)[:3, 3] for k, n in enumerate(sk["joints"])}
    eje = np.array([hueso["right_foot"], hueso["right_shin"], hueso["right_thigh"]])
    y = pos[..., 1]
    dx = pos[..., 0] - np.interp(y, eje[:, 1], eje[:, 0])
    dz = pos[..., 2] - np.interp(y, eje[:, 1], eje[:, 2])
    arco = np.arctan2(dx, dz) * np.hypot(dx, dz)
    rodilla = hueso["right_shin"][1]

    def campana(a0, y0, sa, sy):
        return np.exp(-0.5 * ((arco - a0) / sa) ** 2 - 0.5 * ((y - y0) / sy) ** 2)

    visible = suave(0.80, 0.76, y) * en
    h = (0.004 * campana(0.0, rodilla - 0.006, 0.02, 0.024)
         - 0.0015 * campana(0.03, rodilla - 0.04, 0.012, 0.014)
         - 0.0015 * campana(-0.03, rodilla - 0.04, 0.012, 0.014)
         + 0.002 * campana(0.04, rodilla + 0.065, 0.02, 0.03)
         + 0.0012 * np.exp(-0.5 * ((arco - 0.012) / 0.012) ** 2) * suave(rodilla - 0.05, rodilla - 0.08, y) * suave(0.33, 0.37, y)
         ) * visible * piernas
    ok = en & np.roll(en, 1, 0) & np.roll(en, -1, 0) & np.roll(en, 1, 1) & np.roll(en, -1, 1)
    paso_u = np.linalg.norm(np.gradient(pos, axis=1), axis=-1)
    paso_v = np.linalg.norm(np.gradient(pos, axis=0), axis=-1)
    pendiente[..., 0] = np.where(ok, -np.gradient(h, axis=1) / np.maximum(paso_u, 1e-6), 0)
    pendiente[..., 1] = np.where(ok, np.gradient(h, axis=0) / np.maximum(paso_v, 1e-6), 0)
    k = campana(0.0, rodilla, 0.035, 0.04)
    mancha = ruido(pos, 0.015) * 0.025 + ruido(pos, 0.005) * 0.012
    tinte = ruido(pos + 7.3, 0.02) * 0.012
    mult = np.stack([1 - 0.03 * k + tinte, 1 - 0.07 * k, 1 - 0.08 * k], -1) * (1 + mancha)[..., None]
    campo[en, :3] = (1 + (mult - 1) * (visible * piernas)[..., None])[en]
    campo[en, 3] = 0.0
    borde = en & ~ok
    print("piernas:", int(en.sum()), "texeles | relieve máximo %.1f mm" % (h.max() * 1000),
          "| pendiente máxima %.2f" % np.abs(pendiente).max(), "| alto en el borde de la franja %.2f mm" % (np.abs(h[borde]).max() * 1000))

campo = extender(campo, isla_tex >= 0, 1.0)
ganancia = campo[..., :3]

out = px.copy()
out[..., :3] = np.clip(rgb * ganancia, 0, 1)
q = (np.round(out * 255) / 255).astype(np.float32)
o = bpy.data.images.new("tex", W, H, alpha=True)
o.pixels.foreach_set(np.flipud(q).ravel())
o.filepath_raw = str(tmp / "nuevo.png")
o.file_format = "PNG"
o.save()
o8 = np.round(px * 255).astype(int)
n8 = np.round(pixeles(tmp / "nuevo.png") * 255).astype(int)
dif = np.any(o8 != n8, axis=-1)
tocadas = np.isin(isla_tex, list(prenda.keys())) | en
print("texeles cambiados", int(dif.sum()), "| alfa idéntico", bool((o8[..., 3] == n8[..., 3]).all()),
      "| fuera de las prendas", int((dif & ~tocadas & (isla_tex >= 0)).sum()))

reemplazos = {vista_color: (tmp / "nuevo.png").read_bytes()}
if relieve != 1.0 or piernas > 0:
    vista_relieve = j["images"][j["textures"][j["materials"][0]["normalTexture"]["index"]]["source"]]["bufferView"]
    (tmp / "relieve.png").write_bytes(vista(j, b, vista_relieve))
    nm = pixeles(tmp / "relieve.png")
    Hn, Wn = nm.shape[:2]
    f = campo[..., 3][(np.arange(Hn) * H // Hn)[:, None], (np.arange(Wn) * W // Wn)[None, :]]
    pend = pendiente[(np.arange(Hn) * H // Hn)[:, None], (np.arange(Wn) * W // Wn)[None, :]]
    xy = (nm[..., :2] * 2 - 1) * f[..., None]
    z = np.sqrt(np.clip(1 - (xy ** 2).sum(-1), 1e-6, 1))
    s3 = np.concatenate([xy / z[..., None] + pend, np.ones_like(z)[..., None]], -1)
    s3 /= np.linalg.norm(s3, axis=-1, keepdims=True)
    plano = np.concatenate([(s3 + 1) / 2, nm[..., 3:]], -1)
    tocar = (f < 1) | (np.abs(pend).sum(-1) > 1e-6)
    nm2 = np.where(tocar[..., None], plano, nm)
    o = bpy.data.images.new("relieve", Wn, Hn, alpha=True)
    o.pixels.foreach_set(np.flipud((np.round(nm2 * 255) / 255).astype(np.float32)).ravel())
    o.filepath_raw = str(tmp / "relieve_nuevo.png")
    o.file_format = "PNG"
    o.save()
    r8 = np.round(nm * 255).astype(int)
    s8 = np.round(pixeles(tmp / "relieve_nuevo.png") * 255).astype(int)
    cambio = np.any(r8 != s8, axis=-1)
    print(f"relieve {Wn}x{Hn}: texeles cambiados", int(cambio.sum()), "| fuera de chaqueta y piernas", int((cambio & ~tocar).sum()))
    reemplazos[vista_relieve] = (tmp / "relieve_nuevo.png").read_bytes()
j2 = json.loads(json.dumps(j))
if materiales:
    cara = isla_tex[130, 150]
    piel_islas, pelo_islas = [], []
    for k in np.unique(isla_tex[isla_tex >= 0]):
        msk = (isla_tex == k) & (alfa > 0.5)
        if msk.sum() < 50:
            continue
        r, g, bb = np.median(c8[msk], 0)
        if k != cara and np.nanmin(alto[msk]) > 1.40:
            pelo_islas.append(k)
        elif k in (cara, torso) or (r > 150 and r - bb > 30 and g < 0.79 * r):
            piel_islas.append(k)
    mapa_m = np.zeros((H, W, 2), np.float32)
    mapa_m[..., 0] = np.where(np.isin(isla_tex, piel_islas), piel, 0)
    mapa_m[..., 1] = np.isin(isla_tex, pelo_islas)
    mapa_m = extender(mapa_m, isla_tex >= 0, 0.0)
    rgba = np.zeros((H // 2, W // 2, 4), np.float32)
    rgba[..., :2] = mapa_m.reshape(H // 2, 2, W // 2, 2, 2).mean(axis=(1, 3))
    rgba[..., 3] = 1
    o = bpy.data.images.new("materiales", W // 2, H // 2, alpha=True)
    o.pixels.foreach_set(np.flipud(np.round(rgba * 255) / 255).astype(np.float32).ravel())
    o.filepath_raw = str(tmp / "materiales.png")
    o.file_format = "PNG"
    o.save()
    reemplazos[len(j2["bufferViews"])] = (tmp / "materiales.png").read_bytes()
    j2["images"].append({"mimeType": "image/png", "bufferView": len(j2["bufferViews"])})
    j2["bufferViews"].append({"buffer": 0})
    j2["textures"].append({"source": len(j2["images"]) - 1, "sampler": 0})
    j2["materials"][0]["extras"] = {"pe2MaterialMap": {"index": len(j2["textures"]) - 1}}
    print(f"materiales {W // 2}x{H // 2}: piel", len(piel_islas), "islas,", int((rgba[..., 0] > 0.5).sum()), "texeles | pelo",
          len(pelo_islas), "islas,", int((rgba[..., 1] > 0.5).sum()), "texeles")
binario = bytearray()
for i in sorted(range(len(j2["bufferViews"])), key=lambda i: j2["bufferViews"][i].get("byteOffset", 0)):
    pieza = reemplazos[i] if i in reemplazos else vista(j, b, i)
    while len(binario) % 4:
        binario.append(0)
    j2["bufferViews"][i]["byteOffset"] = len(binario)
    j2["bufferViews"][i]["byteLength"] = len(pieza)
    binario += pieza
while len(binario) % 4:
    binario.append(0)
j2["buffers"][0]["byteLength"] = len(binario)
texto = json.dumps(j2, separators=(",", ":")).encode()
while len(texto) % 4:
    texto += b" "
total = 28 + len(texto) + len(binario)
with open(destino, "wb") as f:
    f.write(b"glTF" + struct.pack("<II", 2, total))
    f.write(struct.pack("<I", len(texto)) + b"JSON" + texto)
    f.write(struct.pack("<I", len(binario)) + b"BIN\x00" + bytes(binario))

j3, b3 = leer(destino)
m3 = malla(j3, b3)
for k in m:
    assert np.array_equal(m[k], m3[k]), k
for k in ("skins", "nodes", "samplers", "scenes", "meshes", "accessors"):
    assert j3[k] == j[k], k
for k in ("materials", "textures", "images"):
    assert j3[k] == j2[k], k
for i, im in enumerate(j3["images"]):
    if i >= len(j["images"]):
        print("imagen", i, "nueva")
        continue
    igual = vista(j3, b3, im["bufferView"]) == vista(j, b, im["bufferView"])
    print("imagen", i, "idéntica" if igual else "reemplazada")
print("sha256", hashlib.sha256(open(destino, "rb").read()).hexdigest(), "bytes", total)
