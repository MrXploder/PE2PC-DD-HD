import bpy
import sys
import json
import struct
import hashlib
import tempfile
from pathlib import Path
import numpy as np

origen, destino = sys.argv[sys.argv.index("--") + 1:][:2]
PASADAS, FUERZA = 8, 0.5
TIPOS = {5126: np.float32, 5125: np.uint32, 5123: np.uint16, 5121: np.uint8}
COMP = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}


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


def desenfocar(img, mask, s):
    r = int(3 * s)
    k = np.exp(-0.5 * (np.arange(-r, r + 1) / s) ** 2)
    k /= k.sum()

    def conv(z):
        z = np.apply_along_axis(lambda f: np.convolve(f, k, "same"), 0, z)
        return np.apply_along_axis(lambda f: np.convolve(f, k, "same"), 1, z)

    num = np.stack([conv(img[..., c] * mask) for c in range(3)], -1)
    return num / np.maximum(conv(mask)[..., None], 1e-6)


def pixeles(ruta):
    im = bpy.data.images.load(str(ruta), check_existing=False)
    W, H = im.size
    px = np.empty(W * H * 4, np.float32)
    im.pixels.foreach_get(px)
    return np.flipud(px.reshape(H, W, 4)).copy()


j, b = leer(origen)
m = malla(j, b)
P, N, UV = (m[k].astype(np.float64) for k in ("POSITION", "NORMAL", "TEXCOORD_0"))
I = m["indices"]
material = j["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"]
vista_color = j["images"][j["textures"][material]["source"]]["bufferView"]
tmp = Path(tempfile.mkdtemp())
(tmp / "color.png").write_bytes(vista(j, b, vista_color))
px = pixeles(tmp / "color.png")
H, W = px.shape[:2]
rgb, alfa = px[..., :3], px[..., 3]

isla = islas(I, UV, P)
mapa, tri = rasterizar(I, UV, np.hstack([P, N]).astype(np.float32), W, H)
isla_tex = np.where(tri >= 0, isla[np.maximum(tri, 0)], -1)
cara, torso = isla_tex[130, 150], isla_tex[960, 740]
de_cara, de_torso = isla_tex == cara, isla_tex == torso
x = np.nan_to_num(mapa[..., 0], nan=9.0)
alto = np.nan_to_num(mapa[..., 1], nan=0.0)
frente = np.nan_to_num(mapa[..., 2], nan=-9.0)
arriba = np.nan_to_num(mapa[..., 4], nan=0.0)
adelante = np.nan_to_num(mapa[..., 5], nan=-1.0)

ref = de_torso & (alto > 1.33) & (alto < 1.39) & (np.abs(x) < 0.035) & (frente > 0) & (alfa > 0.5)
cuello_medio = np.median(rgb[ref], axis=0)
ref_menton = de_cara & (arriba > -0.36) & (arriba < -0.22) & (alto < 1.50) & (np.abs(x) < 0.03) & (alfa > 0.5)
borde = np.median(rgb[ref_menton], axis=0)
print("islas: cara", cara, "torso", torso, "| tono cuello", np.round(cuello_medio * 255).astype(int), "tono mentón", np.round(borde * 255).astype(int))

w_menton = (de_cara * suave(-0.28, -0.50, arriba) * suave(1.51, 1.495, alto)).astype(np.float32)
w_cuello = (de_torso * suave(1.40, 1.45, alto) * (1 - suave(0.065, 0.085, np.abs(x))) * suave(-0.35, -0.05, adelante)).astype(np.float32)
w_menton[w_menton < 0.004] = 0
w_cuello[w_cuello < 0.004] = 0

nuevo = rgb.copy()
y0, y1, x0, x1 = 190, 290, 0, 300
sub = rgb[y0:y1, x0:x1]
wm = w_menton[y0:y1, x0:x1]
franja = (wm > 0.02) & (wm < 0.2) & (alfa[y0:y1, x0:x1] > 0.5)
col = np.zeros((x1 - x0, 3), np.float32)
cnt = np.zeros(x1 - x0, np.float32)
for c in range(x1 - x0):
    if franja[:, c].any():
        col[c] = sub[franja[:, c], c].mean(0)
        cnt[c] = 1
k = np.exp(-0.5 * (np.arange(-12, 13) / 4.0) ** 2)
peso_col = np.convolve(cnt, k, "same")
colz = np.stack([np.convolve(col[:, i] * cnt, k, "same") for i in range(3)], -1) / np.maximum(peso_col, 1e-6)[:, None]
colz[peso_col < 1e-3] = borde
objetivo = colz[None, :, :] * (1 - wm[..., None]) + borde * wm[..., None]
nuevo[y0:y1, x0:x1] = sub * (1 - wm[..., None]) + objetivo * wm[..., None]

y0, y1, x0, x1 = 820, 1024, 460, 1024
sub = rgb[y0:y1, x0:x1]
msk = (de_torso[y0:y1, x0:x1] & (alfa[y0:y1, x0:x1] > 0.02)).astype(np.float32)
baja = desenfocar(sub, msk, 5.0)
t = suave(1.43, 1.50, alto[y0:y1, x0:x1])[..., None]
meta = cuello_medio * (1 - t) + borde * t
ganancia = np.clip(meta / np.maximum(baja, 1e-3), 1.0, 1.8)
nuevo[y0:y1, x0:x1] = sub * (1 + (ganancia - 1) * w_cuello[y0:y1, x0:x1, None])

cambiado = (w_menton > 0.004) | (w_cuello > 0.004)
libre = tri < 0
hecho = cambiado.copy()
for _ in range(4):
    p = np.pad(hecho, 1)
    vecinos = np.stack([p[:-2, 1:-1], p[2:, 1:-1], p[1:-1, :-2], p[1:-1, 2:]])
    frontera = libre & ~hecho & vecinos.any(0)
    if not frontera.any():
        break
    pc = np.pad(nuevo, ((1, 1), (1, 1), (0, 0)))
    suma = np.zeros_like(nuevo)
    cuenta = np.zeros(nuevo.shape[:2], np.float32)
    for dy, dx, v in ((-1, 0, vecinos[0]), (1, 0, vecinos[1]), (0, -1, vecinos[2]), (0, 1, vecinos[3])):
        suma += pc[1 + dy:1 + dy + H, 1 + dx:1 + dx + W] * v[..., None]
        cuenta += v
    nuevo[frontera] = suma[frontera] / cuenta[frontera][:, None]
    hecho |= frontera

out = px.copy()
out[..., :3] = np.clip(nuevo, 0, 1)
q = (np.round(out * 255) / 255).astype(np.float32)
o = bpy.data.images.new("tex", W, H, alpha=True)
o.pixels.foreach_set(np.flipud(q).ravel())
o.filepath_raw = str(tmp / "nuevo.png")
o.file_format = "PNG"
o.save()
o8 = np.round(px * 255).astype(int)
n8 = np.round(pixeles(tmp / "nuevo.png") * 255).astype(int)
dif = np.any(o8 != n8, axis=-1)
print("texeles retocados", int(dif.sum()), "| alfa idéntico", bool((o8[..., 3] == n8[..., 3]).all()), "| fuera de la zona", int((dif & ~hecho).sum()))

piel = np.zeros(len(P), bool)
piel[I[isla == cara].ravel()] = True
cuello = np.zeros(len(P), bool)
cuello[I[isla == torso].ravel()] = True
cuello &= P[:, 1] > 1.36
piel |= cuello
cos70 = np.cos(np.radians(70))
_, grupo = np.unique(np.round(P / 1e-5).astype(np.int64), axis=0, return_inverse=True)
grupo = grupo.ravel()


def unir(base, minimo):
    salida = base.copy()
    for g in np.unique(grupo[piel]):
        miembros = np.where((grupo == g) & piel)[0]
        if len(miembros) < minimo:
            continue
        for i in miembros:
            s = base[miembros[base[miembros] @ base[i] > cos70]].sum(0)
            salida[i] = s / np.linalg.norm(s)
    return salida


normales = unir(N, 2)
tri_piel = (isla == cara) | ((isla == torso) & (P[I].mean(1)[:, 1] > 1.36))
vecinos = {}
for t in np.where(tri_piel)[0]:
    for u in I[t]:
        vecinos.setdefault(grupo[u], set()).update(I[t].tolist())
vecinos = {g: np.fromiter(v, int) for g, v in vecinos.items()}
peso = np.where(cuello & ~np.isin(np.arange(len(P)), I[isla == cara].ravel()), np.clip((P[:, 1] - 1.36) / 0.04, 0, 1), 1.0)
peso = peso * peso * (3 - 2 * peso)
for _ in range(PASADAS):
    previo = normales.copy()
    for i in np.where(piel)[0]:
        if grupo[i] not in vecinos:
            continue
        cand = vecinos[grupo[i]]
        cand = cand[previo[cand] @ previo[i] > cos70]
        n = previo[i] + FUERZA * peso[i] * (previo[cand].mean(0) - previo[i])
        normales[i] = n / np.linalg.norm(n)
normales = unir(normales, 1)
giro = np.degrees(np.arccos(np.clip(np.einsum("ij,ij->i", N, normales), -1, 1)))
print("vértices de piel", int(piel.sum()), "| giro máximo %.1f°, medio %.1f°" % (giro.max(), giro[giro > 0.01].mean()))

prim = j["meshes"][0]["primitives"][0]
acc_n = j["accessors"][prim["attributes"]["NORMAL"]]
assert j["bufferViews"][acc_n["bufferView"]].get("byteStride", 12) == 12 and acc_n["componentType"] == 5126
datos_n = bytearray(vista(j, b, acc_n["bufferView"]))
ini = acc_n.get("byteOffset", 0)
datos_n[ini: ini + acc_n["count"] * 12] = normales.astype(np.float32).tobytes()
reemplazos = {vista_color: (tmp / "nuevo.png").read_bytes(), acc_n["bufferView"]: bytes(datos_n)}

j2 = json.loads(json.dumps(j))
binario = bytearray()
for i in sorted(range(len(j2["bufferViews"])), key=lambda i: j2["bufferViews"][i].get("byteOffset", 0)):
    pieza = reemplazos.get(i, vista(j, b, i))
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
    assert k == "NORMAL" or np.array_equal(m[k], m3[k]), k
for k in ("skins", "nodes", "materials", "textures", "samplers", "scenes", "meshes"):
    assert j3[k] == j[k], k
assert np.allclose(np.linalg.norm(m3["NORMAL"], axis=1), 1, atol=1e-5)
for i, im in enumerate(j3["images"]):
    igual = vista(j3, b3, im["bufferView"]) == vista(j, b, im["bufferView"])
    print("imagen", i, "idéntica" if igual else "reemplazada")
print("sha256", hashlib.sha256(open(destino, "rb").read()).hexdigest(), "bytes", total)
