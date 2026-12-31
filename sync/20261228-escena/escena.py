import bpy
import sys
import json
import struct
import math
import time
import hashlib
import platform
from pathlib import Path

import numpy as np
from mathutils import Vector

AQUI = Path(__file__).resolve().parent
RAIZ = AQUI.parents[1]
GLB = RAIZ / "data/mods/pe2dd/models/bb455a4fa4b6bf73.glb"
SHA_GLB = "a00473de4632e011f6e4e303cb4a00372fd17c14a43ddd45673179c9baf3d6e5"
BLEND = AQUI / "escena.blend"
INFORME = AQUI / "escena.json"
COMPARACIONES = AQUI / "comparaciones"
RENDERS = RAIZ / "data/escena/renders"
TEMPORAL = RAIZ / "data/escena/tmp"

ANCHO, ALTO = 2560, 1920
H_MOTOR = 230.0
FONDO = (0.235, 0.235, 0.25)
LUMA = (0.2126, 0.7152, 0.0722)

LUCES = {
    "luz_principal": {"azimut": -40.0, "elevacion": 40.0, "color": (1.0, 0.93, 0.85), "intensidad": 1.8},
    "luz_relleno": {"azimut": 55.0, "elevacion": 10.0, "color": (0.85, 0.9, 1.0), "intensidad": 0.5},
    "luz_contorno": {"azimut": 145.0, "elevacion": 35.0, "color": (1.0, 1.0, 1.0), "intensidad": 0.7},
}

ENCUADRES = {
    "rostro": {"objetivo": (0.0, 0.0, 1.505), "medio_alto": 0.21, "elevacion": -12.0},
    "cuerpo": {"objetivo": (0.0, 0.0, 0.85), "medio_alto": 0.95, "elevacion": 0.0},
}
VISTAS = {"frontal": 0.0, "tres_cuartos": 40.0, "perfil": 90.0}

MODOS = {
    "estudio": None,
    "color": "color",
    "gris": {"Parche": 0.0, "Relieve": 0.0, "Gris": 1.0, "Zonas": 0.0},
    "motor_A": {"Parche": 0.0, "Relieve": 1.0, "Gris": 0.0, "Zonas": 0.0},
    "motor_A_sin_relieve": {"Parche": 0.0, "Relieve": 0.0, "Gris": 0.0, "Zonas": 0.0},
    "motor_B": {"Parche": 1.0, "Relieve": 1.0, "Gris": 0.0, "Zonas": 0.0},
    "zonas_B": {"Parche": 1.0, "Relieve": 1.0, "Gris": 0.0, "Zonas": 1.0},
    "motor_B_cuello": {"Parche": 1.0, "Relieve": 1.0, "Gris": 0.0, "Zonas": 0.0, "Cuello": 1.0},
    "zonas_B_cuello": {"Parche": 1.0, "Relieve": 1.0, "Gris": 0.0, "Zonas": 1.0, "Cuello": 1.0},
    "normales": {"Parche": 0.0, "Relieve": 0.0, "Gris": 1.0, "Zonas": 0.0, "Normales": 1.0},
    "motor_A_bordes": {"Parche": 0.0, "Relieve": 1.0, "Gris": 0.0, "Zonas": 0.0, "Bordes": 1.0},
    "final": {"Parche": 1.0, "Relieve": 1.0, "Gris": 0.0, "Zonas": 0.0, "Cuello": 1.0, "Bordes": 1.0},
    "zonas_final": {"Parche": 1.0, "Relieve": 1.0, "Gris": 0.0, "Zonas": 1.0, "Cuello": 1.0, "Bordes": 1.0},
    "motor_C": {"Parche": 0.0, "Relieve": 1.0, "Gris": 0.0, "Zonas": 0.0, "Bordes": 1.0, "Piel": 1.0},
    "zonas_C": {"Parche": 0.0, "Relieve": 1.0, "Gris": 0.0, "Zonas": 1.0, "Bordes": 1.0, "Piel": 1.0},
}

ROTULOS = {
    "estudio": "Blender, material original",
    "color": "Solo textura, sin luz",
    "gris": "Solo luz del motor, gris y sin relieve",
    "motor_A": "A · motor estable (812f3ed)",
    "motor_A_sin_relieve": "A sin mapa de normales",
    "motor_B": "B · parche de rostro",
    "zonas_B": "Zonas del parche: rojo pelo, verde piel",
    "motor_B_cuello": "B con zona de cuello corregida (prueba)",
    "zonas_B_cuello": "Zonas con cuello corregido",
    "normales": "Magenta: normal al revés de la cara",
    "motor_A_bordes": "A con bordes suaves",
    "final": "Corregido: luz, cuello y bordes",
    "zonas_final": "Zonas de la luz corregida",
    "motor_C": "C · mapa de materiales: piel y pelo",
    "zonas_C": "Mapa de materiales: rojo pelo, verde piel",
}

COMPARAR = [
    ("A_vs_B", ["motor_A", "motor_B"], ["frontal_rostro", "tres_cuartos_rostro", "perfil_rostro", "frontal_cuerpo", "tres_cuartos_cuerpo", "perfil_cuerpo"]),
    ("diagnostico", ["color", "gris", "motor_A"], ["frontal_rostro", "tres_cuartos_rostro", "perfil_rostro"]),
    ("relieve", ["motor_A_sin_relieve", "motor_A"], ["frontal_rostro", "tres_cuartos_rostro"]),
    ("zonas", ["motor_B", "zonas_B"], ["frontal_rostro", "frontal_cuerpo", "perfil_rostro"]),
    ("estudio_vs_A", ["estudio", "motor_A"], ["frontal_rostro", "tres_cuartos_cuerpo"]),
    ("B_vs_B_cuello", ["motor_B", "motor_B_cuello"], ["frontal_rostro", "tres_cuartos_rostro", "perfil_rostro"]),
    ("zonas_cuello", ["zonas_B", "zonas_B_cuello"], ["frontal_rostro", "frontal_cuerpo"]),
    ("A_vs_B_cuello", ["motor_A", "motor_B_cuello"], ["frontal_rostro", "tres_cuartos_rostro"]),
    ("normales", ["gris", "normales"], ["perfil_rostro", "tres_cuartos_rostro", "tres_cuartos_cuerpo", "perfil_cuerpo"]),
]


def argumentos():
    args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    opciones = {"solo_blend": "--solo-blend" in args, "sin_comparar": "--sin-comparar" in args, "camaras": None, "modos": None, "modelo": None, "carpeta": None, "antes": None, "despues": None, "tema": None}
    for nombre in ("modelo", "carpeta", "antes", "despues", "tema"):
        clave = f"--{nombre}"
        if clave in args:
            opciones[nombre] = args[args.index(clave) + 1]
    for nombre in ("camaras", "modos"):
        clave = f"--{nombre}"
        if clave in args:
            opciones[nombre] = args[args.index(clave) + 1].split(",")
    return opciones


def sha256(ruta):
    h = hashlib.sha256()
    with open(ruta, "rb") as f:
        for bloque in iter(lambda: f.read(1 << 20), b""):
            h.update(bloque)
    return h.hexdigest()


def direccion(azimut, elevacion):
    a, e = math.radians(azimut), math.radians(elevacion)
    return Vector((math.sin(a) * math.cos(e), -math.cos(a) * math.cos(e), math.sin(e)))


class Nodos:
    def __init__(self, arbol):
        self.arbol = arbol
        self.cuenta = 0

    def nuevo(self, tipo, **props):
        n = self.arbol.nodes.new(tipo)
        for k, v in props.items():
            setattr(n, k, v)
        n.location = ((self.cuenta % 16) * 220, -(self.cuenta // 16) * 260)
        self.cuenta += 1
        return n

    def dar(self, socket, valor):
        if isinstance(valor, bpy.types.NodeSocket):
            self.arbol.links.new(valor, socket)
        else:
            socket.default_value = valor

    def m(self, op, a, b=0.0, limitar=False):
        n = self.nuevo("ShaderNodeMath", operation=op, use_clamp=limitar)
        self.dar(n.inputs[0], a)
        self.dar(n.inputs[1], b)
        return n.outputs[0]

    def v(self, op, a, b=(0.0, 0.0, 0.0), escala=None):
        n = self.nuevo("ShaderNodeVectorMath", operation=op)
        self.dar(n.inputs[0], a)
        self.dar(n.inputs[1], b)
        if escala is not None:
            self.dar(n.inputs["Scale"], escala)
        return n.outputs["Value"] if op in ("DOT_PRODUCT", "LENGTH") else n.outputs["Vector"]

    def ss(self, e0, e1, x):
        n = self.nuevo("ShaderNodeMapRange", data_type="FLOAT", interpolation_type="SMOOTHSTEP", clamp=True)
        self.dar(n.inputs["Value"], x)
        n.inputs["From Min"].default_value = e0
        n.inputs["From Max"].default_value = e1
        return n.outputs["Result"]

    def xyz(self, a):
        n = self.nuevo("ShaderNodeSeparateXYZ")
        self.dar(n.inputs[0], a)
        return n.outputs

    def vec(self, x, y, z):
        n = self.nuevo("ShaderNodeCombineXYZ")
        for i, c in enumerate((x, y, z)):
            self.dar(n.inputs[i], c)
        return n.outputs[0]

    def mezcla(self, a, b, f):
        return self.v("ADD", a, self.v("SCALE", self.v("SUBTRACT", b, a), escala=f))

    def canal_srgb(self, x, decodificar):
        if decodificar:
            bajo = self.m("DIVIDE", x, 12.92)
            alto = self.m("POWER", self.m("DIVIDE", self.m("ADD", x, 0.055), 1.055), 2.4)
            corte = self.m("LESS_THAN", x, 0.04045)
        else:
            bajo = self.m("MULTIPLY", x, 12.92)
            alto = self.m("SUBTRACT", self.m("MULTIPLY", self.m("POWER", self.m("MAXIMUM", x, 0.0), 1 / 2.4), 1.055), 0.055)
            corte = self.m("LESS_THAN", x, 0.0031308)
        return self.m("ADD", self.m("MULTIPLY", bajo, corte), self.m("MULTIPLY", alto, self.m("SUBTRACT", 1.0, corte)))

    def srgb(self, a, decodificar):
        c = self.xyz(a)
        return self.vec(*(self.canal_srgb(c[i], decodificar) for i in range(3)))


def conducir(socket, objetivos, expresion):
    d = socket.driver_add("default_value").driver
    d.type = "SCRIPTED"
    for nombre, (tipo, ident, ruta) in objetivos.items():
        var = d.variables.new()
        var.name = nombre
        var.type = "SINGLE_PROP"
        var.targets[0].id_type = tipo
        var.targets[0].id = ident
        var.targets[0].data_path = ruta
    d.expression = expresion


def grupo_motor(color, normal, luces, materiales):
    g = bpy.data.node_groups.new("motor_luz", "ShaderNodeTree")
    for nombre, valor in (("Parche", 0.0), ("Relieve", 1.0), ("Gris", 0.0), ("Zonas", 0.0), ("Cuello", 0.0), ("Normales", 0.0), ("Bordes", 0.0), ("Piel", 0.0)):
        s = g.interface.new_socket(nombre, in_out="INPUT", socket_type="NodeSocketFloat")
        s.default_value = valor
    g.interface.new_socket("Emision", in_out="OUTPUT", socket_type="NodeSocketColor")
    g.interface.new_socket("Alfa", in_out="OUTPUT", socket_type="NodeSocketFloat")
    t = Nodos(g)
    entrada = t.nuevo("NodeGroupInput").outputs
    salida = t.nuevo("NodeGroupOutput")

    uv = t.nuevo("ShaderNodeUVMap", uv_map="UVMap").outputs["UV"]
    tex = t.nuevo("ShaderNodeTexImage", image=color, interpolation="Linear", extension="EXTEND")
    t.dar(tex.inputs["Vector"], uv)
    rel = t.nuevo("ShaderNodeTexImage", image=normal, interpolation="Linear", extension="EXTEND")
    t.dar(rel.inputs["Vector"], uv)
    nm = t.nuevo("ShaderNodeNormalMap", space="TANGENT", uv_map="UVMap")
    t.dar(nm.inputs["Color"], rel.outputs["Color"])
    t.dar(nm.inputs["Strength"], entrada["Relieve"])
    n = nm.outputs["Normal"]
    mapa = t.nuevo("ShaderNodeTexImage", image=materiales, interpolation="Linear", extension="EXTEND")
    t.dar(mapa.inputs["Vector"], uv)
    canales = t.nuevo("ShaderNodeSeparateColor")
    t.dar(canales.inputs[0], mapa.outputs["Color"])
    piel_m = t.m("MULTIPLY", canales.outputs[0], entrada["Piel"])
    pelo_m = t.m("MULTIPLY", canales.outputs[1], entrada["Piel"])

    albedo_real = t.srgb(tex.outputs["Color"], False)
    albedo = t.mezcla(albedo_real, (0.5, 0.5, 0.5), entrada["Gris"])
    recorte = t.m("SUBTRACT", 1.0, t.m("LESS_THAN", tex.outputs["Alpha"], 0.5))
    suave = t.m("MULTIPLY", t.m("MULTIPLY", tex.outputs["Alpha"], 2.0, True), t.m("GREATER_THAN", tex.outputs["Alpha"], 0.004))
    alfa = t.m("ADD", recorte, t.m("MULTIPLY", t.m("SUBTRACT", suave, recorte), entrada["Bordes"]))

    vista_n = t.nuevo("ShaderNodeVectorTransform", vector_type="VECTOR", convert_from="CAMERA", convert_to="WORLD")
    vista_n.inputs["Vector"].default_value = (0.0, 0.0, -1.0)
    vista = t.v("NORMALIZE", vista_n.outputs[0])

    fondo = t.nuevo("ShaderNodeCombineXYZ", label="Fondo bk")
    direcciones, colores = [], []
    for obj in luces:
        dn = t.nuevo("ShaderNodeCombineXYZ", label=f"{obj.name} direccion")
        cn = t.nuevo("ShaderNodeCombineXYZ", label=f"{obj.name} color")
        for i in range(3):
            conducir(dn.inputs[i], {"a": ("OBJECT", obj, f"matrix_world[2][{i}]")}, "a")
            conducir(cn.inputs[i], {"c": ("LIGHT", obj.data, f"color[{i}]"), "e": ("LIGHT", obj.data, "energy")}, "c*e")
        direcciones.append(dn.outputs[0])
        colores.append(cn.outputs[0])

    c = fondo.outputs[0]
    for d, col in zip(direcciones, colores):
        ndl = t.v("DOT_PRODUCT", d, n)
        envoltura = t.m("MAXIMUM", t.m("DIVIDE", t.m("ADD", ndl, 0.15), 1.15), 0.0)
        i = t.m("ADD", 0.055, t.m("MULTIPLY", envoltura, 0.945))
        borde = t.m("MAXIMUM", t.m("SUBTRACT", 1.0, t.m("DIVIDE", t.m("ABSOLUTE", ndl), 0.45)), 0.0)
        dispersion = t.m("MULTIPLY", piel_m, t.m("MULTIPLY", borde, borde))
        por_canal = [t.m("ADD", i, t.m("MULTIPLY", dispersion, k)) for k in (0.12, 0.035, 0.01)]
        c = t.v("ADD", c, t.v("MULTIPLY", col, t.vec(*por_canal)))
    luz = t.v("MAXIMUM", c, (0.0, 0.0, 0.0))
    neutro = t.v("DOT_PRODUCT", luz, LUMA)
    mezcla_luz = t.v("ADD", t.v("SCALE", luz, escala=0.88), t.v("SCALE", (1.0, 1.0, 1.0), escala=t.m("MULTIPLY", neutro, 0.12)))
    rgb_a = t.v("MULTIPLY", t.v("MULTIPLY", albedo, mezcla_luz), (0.98, 1.0, 1.035))

    uvc = t.xyz(uv)
    x = t.m("MULTIPLY", t.m("FRACT", uvc[0]), 2048.0)
    y = t.m("MULTIPLY", t.m("FRACT", t.m("SUBTRACT", 1.0, uvc[1])), 1024.0)
    pelo = t.m("MULTIPLY", t.m("MULTIPLY", t.ss(285.0, 317.0, x), t.m("SUBTRACT", 1.0, t.ss(1010.0, 1030.0, x))), t.m("SUBTRACT", 1.0, t.ss(236.0, 252.0, y)))
    cara_parche = t.m("MULTIPLY", t.m("SUBTRACT", 1.0, t.ss(282.0, 305.0, x)), t.m("SUBTRACT", 1.0, t.ss(247.0, 260.0, y)))
    sin_mano = t.m("ADD", t.m("MULTIPLY", t.ss(80.0, 90.0, x), t.m("SUBTRACT", 1.0, t.ss(258.0, 262.0, y))), t.m("MULTIPLY", t.ss(126.0, 134.0, x), t.ss(258.0, 262.0, y)))
    menton = t.m("MULTIPLY", t.m("MULTIPLY", sin_mano, t.m("SUBTRACT", 1.0, t.ss(200.0, 212.0, x))), t.m("SUBTRACT", 1.0, t.ss(268.0, 274.0, y)))
    cara = t.m("ADD", cara_parche, t.m("MULTIPLY", t.m("SUBTRACT", t.m("MAXIMUM", cara_parche, menton), cara_parche), entrada["Cuello"]))
    cuello_parche = t.m("MULTIPLY", t.ss(1022.0, 1040.0, x), t.m("SUBTRACT", 1.0, t.ss(1140.0, 1164.0, x)))
    cuello_isla = t.m("MULTIPLY", t.m("MULTIPLY", t.ss(876.0, 888.0, x), t.m("SUBTRACT", 1.0, t.ss(997.0, 1009.0, x))), t.ss(905.0, 917.0, y))
    cuello = t.m("ADD", cuello_parche, t.m("MULTIPLY", t.m("SUBTRACT", cuello_isla, cuello_parche), entrada["Cuello"]))
    ar_real = t.xyz(albedo_real)
    piel = t.m("MULTIPLY", t.m("MAXIMUM", cara, cuello), t.ss(0.015, 0.12, t.m("SUBTRACT", ar_real[0], ar_real[2])))
    frente = t.m("MINIMUM", t.m("MAXIMUM", t.v("DOT_PRODUCT", n, vista), 0.0), 1.0)
    energia = t.m("MINIMUM", neutro, 1.0)
    sombra = t.m("SUBTRACT", 1.0, t.ss(0.25, 0.95, neutro))
    rebote = t.m("MULTIPLY", t.m("MULTIPLY", 0.42, sombra), t.m("SUBTRACT", 1.0, t.m("EXPONENT", t.m("MULTIPLY", -3.0, energia))))
    forma = t.m("ADD", 0.87, t.m("MULTIPLY", 0.13, frente))
    destino = t.v("ADD", t.v("SCALE", rgb_a, escala=forma), t.v("SCALE", albedo, escala=rebote))
    rgb_b = t.mezcla(rgb_a, destino, piel)
    clave = None
    for d, col in zip(direcciones, colores):
        aporte = t.v("SCALE", d, escala=t.v("DOT_PRODUCT", col, LUMA))
        clave = aporte if clave is None else t.v("ADD", clave, aporte)
    largo = t.v("LENGTH", clave)
    h = t.v("ADD", vista, t.v("SCALE", clave, escala=t.m("DIVIDE", 1.0, t.m("MAXIMUM", largo, 0.0001))))
    medio = t.v("SCALE", h, escala=t.m("DIVIDE", 1.0, t.m("MAXIMUM", t.v("LENGTH", h), 0.0001)))
    espec = t.m("MINIMUM", t.m("MAXIMUM", t.v("DOT_PRODUCT", n, medio), 0.0), 1.0)
    brillo = t.m("ADD", t.m("MULTIPLY", t.m("MULTIPLY", pelo, 0.28), t.m("POWER", espec, 18.0)), t.m("MULTIPLY", t.m("MULTIPLY", piel, 0.045), t.m("POWER", espec, 12.0)))
    brillo = t.m("MULTIPLY", t.m("MULTIPLY", brillo, t.m("MINIMUM", energia, largo)), t.ss(0.0, 0.3, frente))
    rgb_b = t.v("ADD", rgb_b, t.v("SCALE", (1.0, 0.97, 0.92), escala=brillo))
    rgb = t.mezcla(rgb_a, rgb_b, entrada["Parche"])
    brillo_c = t.m("ADD", t.m("MULTIPLY", t.m("MULTIPLY", pelo_m, 0.28), t.m("POWER", espec, 18.0)), t.m("MULTIPLY", t.m("MULTIPLY", piel_m, 0.05), t.m("POWER", espec, 16.0)))
    brillo_c = t.m("MULTIPLY", t.m("MULTIPLY", brillo_c, t.m("MINIMUM", energia, largo)), t.ss(0.0, 0.3, frente))
    rgb = t.v("ADD", rgb, t.v("SCALE", (1.0, 0.97, 0.92), escala=brillo_c))

    cs = t.xyz(rgb)
    pico = t.m("MAXIMUM", t.m("MAXIMUM", cs[0], cs[1]), cs[2])
    exceso = t.m("MAXIMUM", t.m("SUBTRACT", pico, 0.68), 0.0)
    mapeado = t.m("ADD", 0.68, t.m("DIVIDE", t.m("MULTIPLY", exceso, 0.32), t.m("ADD", 0.32, exceso)))
    rgb = t.v("SCALE", rgb, escala=t.m("DIVIDE", mapeado, t.m("MAXIMUM", pico, 0.68)))

    base = t.m("MULTIPLY", t.v("DOT_PRODUCT", albedo_real, LUMA), 0.45)
    pelo_z = t.m("ADD", pelo, t.m("MULTIPLY", t.m("SUBTRACT", canales.outputs[1], pelo), entrada["Piel"]))
    piel_z = t.m("ADD", piel, t.m("MULTIPLY", t.m("SUBTRACT", canales.outputs[0], piel), entrada["Piel"]))
    zonas = t.v("ADD", t.v("SCALE", (1.0, 1.0, 1.0), escala=base), t.v("ADD", t.v("SCALE", (0.85, 0.12, 0.08), escala=pelo_z), t.v("SCALE", (0.08, 0.75, 0.2), escala=piel_z)))
    rgb = t.mezcla(rgb, zonas, entrada["Zonas"])
    rgb = t.v("MINIMUM", t.v("MAXIMUM", rgb, (0.0, 0.0, 0.0)), (1.0, 1.0, 1.0))
    geo = t.nuevo("ShaderNodeNewGeometry").outputs
    invertida = t.m("LESS_THAN", t.v("DOT_PRODUCT", geo["True Normal"], geo["Normal"]), 0.0)
    rgb = t.mezcla(rgb, (1.0, 0.0, 1.0), t.m("MULTIPLY", invertida, entrada["Normales"]))

    t.dar(salida.inputs["Emision"], t.srgb(rgb, True))
    t.dar(salida.inputs["Alfa"], alfa)
    return g, fondo


def material_emision(nombre, construir):
    mat = bpy.data.materials.new(nombre)
    if mat.node_tree is None:
        mat.use_nodes = True
    arbol = mat.node_tree
    for nodo in list(arbol.nodes):
        arbol.nodes.remove(nodo)
    t = Nodos(arbol)
    color, alfa = construir(t)
    em = t.nuevo("ShaderNodeEmission")
    t.dar(em.inputs["Color"], color)
    tr = t.nuevo("ShaderNodeBsdfTransparent")
    mx = t.nuevo("ShaderNodeMixShader")
    t.dar(mx.inputs[0], alfa)
    t.dar(mx.inputs[1], tr.outputs[0])
    t.dar(mx.inputs[2], em.outputs[0])
    out = t.nuevo("ShaderNodeOutputMaterial")
    t.dar(out.inputs["Surface"], mx.outputs[0])
    mat.surface_render_method = "DITHERED"
    mat.use_backface_culling = True
    mat.use_fake_user = True
    return mat


def revisar_material(mat):
    nodos = mat.node_tree.nodes
    texturas = [n for n in nodos if n.type == "TEX_IMAGE"]
    normal = next(n for n in nodos if n.type == "NORMAL_MAP")
    textura_normal = normal.inputs["Color"].links[0].from_node
    principled = next(n for n in nodos if n.type == "BSDF_PRINCIPLED")
    textura_color = principled.inputs["Base Color"].links[0].from_node
    alfa = principled.inputs["Alpha"].links[0].from_node if principled.inputs["Alpha"].links else None
    return textura_color.image, textura_normal.image, {
        "color_espacio": textura_color.image.colorspace_settings.name,
        "normal_espacio": textura_normal.image.colorspace_settings.name,
        "normal_map_espacio": normal.space,
        "normal_map_uv": normal.uv_map,
        "normal_map_fuerza": normal.inputs["Strength"].default_value,
        "texturas": [(n.image.name, list(n.image.size), n.interpolation, n.extension) for n in texturas],
        "transparencia": {
            "metodo": mat.surface_render_method,
            "recorte_por_nodos": bool(alfa and alfa.type == "MATH"),
            "doble_cara": not mat.use_backface_culling,
        },
        "ok": textura_color.image.colorspace_settings.name == "sRGB"
        and textura_normal.image.colorspace_settings.name == "Non-Color"
        and normal.space == "TANGENT",
    }


def mapa_materiales():
    d = GLB.read_bytes()
    n = struct.unpack_from("<I", d, 12)[0]
    j = json.loads(d[20:20 + n])
    binario = d[28 + n:]
    ref = j["materials"][0].get("extras", {}).get("pe2MaterialMap")
    if ref is None:
        im = bpy.data.images.new("sin_materiales", 1, 1, alpha=True)
        im.pixels[:] = (0.0, 0.0, 0.0, 1.0)
    else:
        v = j["bufferViews"][j["images"][j["textures"][ref["index"]]["source"]]["bufferView"]]
        TEMPORAL.mkdir(parents=True, exist_ok=True)
        ruta = TEMPORAL / f"materiales_{GLB.stem}.png"
        ruta.write_bytes(binario[v.get("byteOffset", 0): v.get("byteOffset", 0) + v["byteLength"]])
        im = bpy.data.images.load(str(ruta), check_existing=False)
        im.pack()
    im.colorspace_settings.name = "Non-Color"
    return im


def construir():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    escena = bpy.context.scene
    escena.name = "escena"
    bpy.ops.import_scene.gltf(filepath=str(GLB))

    malla = next(o for o in escena.objects if o.type == "MESH" and o.find_armature())
    esqueleto = malla.find_armature()
    for o in escena.objects:
        if o not in (malla, esqueleto):
            o.hide_render = True
            o.hide_set(True)
    me = malla.data
    me.calc_loop_triangles()
    textura_color, textura_normal, revision = revisar_material(malla.active_material)
    revision.update({
        "vertices": len(me.vertices),
        "triangulos": len(me.loop_triangles),
        "articulaciones": len(esqueleto.data.bones),
        "grupos": len(malla.vertex_groups),
        "normales_propias": me.has_custom_normals,
        "modificadores": [(m.type, m.object.name == esqueleto.name if m.type == "ARMATURE" else None) for m in malla.modifiers],
        "pose": esqueleto.data.pose_position,
        "animaciones": len(bpy.data.actions),
    })

    luces = []
    for nombre, p in LUCES.items():
        dato = bpy.data.lights.new(nombre, "SUN")
        dato.color = p["color"]
        dato.energy = p["intensidad"]
        dato.use_shadow = False
        dato.angle = math.radians(0.5)
        obj = bpy.data.objects.new(nombre, dato)
        escena.collection.objects.link(obj)
        d = direccion(p["azimut"], p["elevacion"])
        obj.location = Vector((0.0, 0.0, 1.0)) + d * 2.5
        obj.rotation_euler = d.to_track_quat("Z", "Y").to_euler()
        luces.append(obj)

    for encuadre, e in ENCUADRES.items():
        for vista, azimut in VISTAS.items():
            dato = bpy.data.cameras.new(f"{vista}_{encuadre}")
            dato.sensor_fit = "HORIZONTAL"
            dato.sensor_width = 36.0
            dato.lens = 36.0 * H_MOTOR / 320.0
            dato.clip_start = 0.01
            obj = bpy.data.objects.new(f"{vista}_{encuadre}", dato)
            escena.collection.objects.link(obj)
            distancia = e["medio_alto"] / (120.0 / H_MOTOR)
            objetivo = Vector(e["objetivo"])
            obj.location = objetivo + direccion(azimut, e["elevacion"]) * distancia
            obj.rotation_euler = (objetivo - obj.location).to_track_quat("-Z", "Y").to_euler()
    escena.camera = bpy.data.objects["frontal_rostro"]

    mundo = bpy.data.worlds.new("sin_luz_ambiente")
    mundo.color = (0.0, 0.0, 0.0)
    escena.world = mundo
    if mundo.node_tree is None:
        mundo.use_nodes = True
    fondo_mundo = next((n for n in mundo.node_tree.nodes if n.type == "BACKGROUND"), None)
    if fondo_mundo:
        fondo_mundo.inputs["Color"].default_value = (0.0, 0.0, 0.0, 1.0)
        fondo_mundo.inputs["Strength"].default_value = 0.0

    escena.render.engine = "BLENDER_EEVEE"
    escena.eevee.taa_render_samples = 32
    escena.render.resolution_x, escena.render.resolution_y = ANCHO, ALTO
    escena.render.resolution_percentage = 100
    escena.render.film_transparent = True
    escena.render.dither_intensity = 0.0
    escena.render.image_settings.file_format = "PNG"
    escena.render.image_settings.color_mode = "RGBA"
    escena.render.image_settings.color_depth = "8"
    escena.display_settings.display_device = "sRGB"
    escena.view_settings.view_transform = "Standard"
    escena.view_settings.look = "None"
    escena.view_settings.exposure = 0.0
    escena.view_settings.gamma = 1.0

    grupo, _ = grupo_motor(textura_color, textura_normal, luces, mapa_materiales())

    def solo_color(t):
        uv = t.nuevo("ShaderNodeUVMap", uv_map="UVMap").outputs["UV"]
        tex = t.nuevo("ShaderNodeTexImage", image=textura_color, interpolation="Linear", extension="EXTEND")
        t.dar(tex.inputs["Vector"], uv)
        return tex.outputs["Color"], t.m("SUBTRACT", 1.0, t.m("LESS_THAN", tex.outputs["Alpha"], 0.5))

    def con_grupo(valores):
        def armar(t):
            nodo = t.nuevo("ShaderNodeGroup")
            nodo.node_tree = grupo
            for k, v in valores.items():
                nodo.inputs[k].default_value = v
            return nodo.outputs["Emision"], nodo.outputs["Alfa"]
        return armar

    capa_base = escena.view_layers[0]
    capa_base.name = "estudio"
    for modo, valores in MODOS.items():
        if valores is None:
            continue
        mat = material_emision(f"modo_{modo}", solo_color if valores == "color" else con_grupo(valores))
        capa = escena.view_layers.new(modo)
        capa.material_override = mat
    escena.render.use_single_layer = True

    bpy.context.view_layer.update()
    escena.frame_set(1)
    return escena, revision


def guardar_blend():
    bpy.ops.file.pack_all()
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=str(BLEND), compress=True)


def leer_png(ruta):
    im = bpy.data.images.load(str(ruta), check_existing=False)
    w, h = im.size
    a = np.empty(w * h * 4, np.float32)
    im.pixels.foreach_get(a)
    bpy.data.images.remove(im)
    return np.flipud(a.reshape(h, w, 4))


def escribir_png(ruta, rgb):
    h, w = rgb.shape[:2]
    rgba = np.ones((h, w, 4), np.float32)
    rgba[..., :3] = np.clip(rgb, 0.0, 1.0)
    im = bpy.data.images.new(ruta.stem, w, h, alpha=False)
    im.pixels.foreach_set(np.flipud(rgba).ravel())
    im.filepath_raw = str(ruta)
    im.file_format = "PNG"
    im.save()
    bpy.data.images.remove(im)


def renderizar(escena, camaras, modos):
    RENDERS.mkdir(parents=True, exist_ok=True)
    TEMPORAL.mkdir(parents=True, exist_ok=True)
    escena.render.use_single_layer = False
    hechos = []
    for camara in camaras:
        escena.camera = bpy.data.objects[camara]
        for modo in modos:
            for capa in escena.view_layers:
                capa.use = capa.name == modo
            escena.frame_set(1)
            tmp = TEMPORAL / f"{camara}__{modo}.png"
            escena.render.filepath = str(tmp)
            t0 = time.time()
            bpy.ops.render.render(write_still=True)
            px = leer_png(tmp)
            rgb = px[..., :3] * px[..., 3:4] + np.array(FONDO, np.float32) * (1.0 - px[..., 3:4])
            destino = RENDERS / f"{camara}__{modo}.png"
            escribir_png(destino, rgb)
            tmp.unlink()
            hechos.append({"camara": camara, "modo": modo, "archivo": str(destino.relative_to(RAIZ)), "segundos": round(time.time() - t0, 1)})
            print(f"[escena] {camara} {modo} {hechos[-1]['segundos']} s", flush=True)
    for capa in escena.view_layers:
        capa.use = True
    escena.render.use_single_layer = True
    return hechos


def rotulo(texto, ancho, alto):
    if "rotulos" not in bpy.data.scenes:
        r = bpy.data.scenes.new("rotulos")
        r.render.engine = "BLENDER_EEVEE"
        r.eevee.taa_render_samples = 16
        r.render.dither_intensity = 0.0
        r.view_settings.view_transform = "Standard"
        r.render.image_settings.file_format = "PNG"
        r.render.image_settings.color_mode = "RGB"
        mundo = bpy.data.worlds.new("rotulos")
        mundo.color = (0.012, 0.012, 0.014)
        if mundo.node_tree is None:
            mundo.use_nodes = True
        fondo = next((n for n in mundo.node_tree.nodes if n.type == "BACKGROUND"), None)
        if fondo:
            fondo.inputs["Color"].default_value = (0.012, 0.012, 0.014, 1.0)
            fondo.inputs["Strength"].default_value = 1.0
        r.world = mundo
        txt = bpy.data.curves.new("rotulo", "FONT")
        txt.align_x = "CENTER"
        txt.align_y = "CENTER"
        txt.size = 0.5
        obj = bpy.data.objects.new("rotulo", txt)
        mat = bpy.data.materials.new("rotulo")
        if mat.node_tree is None:
            mat.use_nodes = True
        for n in list(mat.node_tree.nodes):
            mat.node_tree.nodes.remove(n)
        em = mat.node_tree.nodes.new("ShaderNodeEmission")
        em.inputs["Color"].default_value = (0.85, 0.85, 0.85, 1.0)
        out = mat.node_tree.nodes.new("ShaderNodeOutputMaterial")
        mat.node_tree.links.new(em.outputs[0], out.inputs["Surface"])
        txt.materials.append(mat)
        r.collection.objects.link(obj)
        cam = bpy.data.objects.new("rotulo_cam", bpy.data.cameras.new("rotulo_cam"))
        cam.data.type = "ORTHO"
        cam.location = (0.0, 0.0, 5.0)
        r.collection.objects.link(cam)
        r.camera = cam
    r = bpy.data.scenes["rotulos"]
    r.render.resolution_x, r.render.resolution_y = ancho, alto
    r.camera.data.ortho_scale = ancho / alto
    r.objects["rotulo"].data.body = texto
    tmp = TEMPORAL / "rotulo.png"
    r.render.filepath = str(tmp)
    bpy.ops.render.render(write_still=True, scene="rotulos")
    px = leer_png(tmp)[..., :3]
    tmp.unlink()
    return px


def comparar(camaras, modos):
    COMPARACIONES.mkdir(parents=True, exist_ok=True)
    hechas = []
    for tema, lista, tomas in COMPARAR:
        for camara in tomas:
            rutas = [RENDERS / f"{camara}__{m}.png" for m in lista]
            if camara not in camaras or any(m not in modos for m in lista) or not all(r.exists() for r in rutas):
                continue
            paneles = []
            for m, r in zip(lista, rutas):
                px = leer_png(r)[..., :3]
                h, w = px.shape[:2]
                px = px.reshape(h // 2, 2, w // 2, 2, 3).mean(axis=(1, 3))
                paneles.append(np.vstack([rotulo(ROTULOS[m], w // 2, 64), px]))
            sep = np.full((paneles[0].shape[0], 8, 3), 0.9, np.float32)
            filas = [paneles[0]]
            for p in paneles[1:]:
                filas += [sep, p]
            destino = COMPARACIONES / f"{tema}__{camara}.png"
            escribir_png(destino, np.hstack(filas))
            hechas.append(str(destino.relative_to(RAIZ)))
            print(f"[escena] comparacion {destino.name}", flush=True)
    return hechas


def antes_despues(antes, despues, tema, camaras):
    COMPARACIONES.mkdir(parents=True, exist_ok=True)
    hechas = []
    for camara in camaras:
        paneles = []
        for etiqueta, (carpeta, modo) in (("Antes", antes.split(":")), ("Después", despues.split(":"))):
            ruta = RENDERS / carpeta / f"{camara}__{modo}.png" if carpeta != "." else RENDERS / f"{camara}__{modo}.png"
            if not ruta.exists():
                break
            px = leer_png(ruta)[..., :3]
            h, w = px.shape[:2]
            px = px.reshape(h // 2, 2, w // 2, 2, 3).mean(axis=(1, 3))
            paneles.append(np.vstack([rotulo(f"{etiqueta} · {ROTULOS[modo]}", w // 2, 64), px]))
        if len(paneles) != 2:
            continue
        sep = np.full((paneles[0].shape[0], 8, 3), 0.9, np.float32)
        destino = COMPARACIONES / f"{tema}__{camara}.png"
        escribir_png(destino, np.hstack([paneles[0], sep, paneles[1]]))
        hechas.append(str(destino.relative_to(RAIZ)))
        print(f"[escena] comparacion {destino.name}", flush=True)
    return hechas


def informe(escena, revision, sha_antes, renders, comparaciones):
    datos = json.loads(INFORME.read_text()) if INFORME.exists() else {}
    datos.update({
        "fecha": time.strftime("%Y-%m-%d %H:%M:%S"),
        "blender": bpy.app.version_string,
        "sistema": platform.platform(),
        "glb": {"ruta": str(GLB.relative_to(RAIZ)), "sha256_esperado": SHA_GLB, "sha256_antes": sha_antes, "sha256_despues": sha256(GLB)},
        "blend": {"ruta": str(BLEND.relative_to(RAIZ)), "sha256": sha256(BLEND) if BLEND.exists() else None},
        "render": {
            "motor": escena.render.engine,
            "muestras": escena.eevee.taa_render_samples,
            "resolucion": [escena.render.resolution_x, escena.render.resolution_y],
            "fondo_compuesto": FONDO,
            "gestion_color": {
                "pantalla": escena.display_settings.display_device,
                "vista": escena.view_settings.view_transform,
                "look": escena.view_settings.look,
                "exposicion": escena.view_settings.exposure,
                "gamma": escena.view_settings.gamma,
            },
        },
        "luces": {
            o.name: {
                "tipo": o.data.type,
                "posicion": [round(c, 4) for c in o.location],
                "rotacion_grados": [round(math.degrees(c), 3) for c in o.rotation_euler],
                "hacia_la_luz": [round(o.matrix_world[i][2], 4) for i in range(3)],
                "color": [round(c, 4) for c in o.data.color],
                "intensidad": o.data.energy,
                "sombra": o.data.use_shadow,
            }
            for o in escena.objects if o.type == "LIGHT"
        },
        "camaras": {
            o.name: {
                "posicion": [round(c, 4) for c in o.location],
                "rotacion_grados": [round(math.degrees(c), 3) for c in o.rotation_euler],
                "lente_mm": round(o.data.lens, 3),
                "sensor_mm": o.data.sensor_width,
            }
            for o in escena.objects if o.type == "CAMERA"
        },
    })
    if revision:
        datos["modelo"] = revision
    if renders:
        previos = {(r["camara"], r["modo"]): r for r in datos.get("renders", [])}
        previos.update({(r["camara"], r["modo"]): r for r in renders})
        datos["renders"] = list(previos.values())
    if comparaciones:
        datos["comparaciones"] = sorted(set(datos.get("comparaciones", [])) | set(comparaciones))
    INFORME.write_text(json.dumps(datos, indent=2, ensure_ascii=False) + "\n")


def principal():
    global GLB, RENDERS
    op = argumentos()
    camaras = op["camaras"] or [f"{v}_{e}" for e in ENCUADRES for v in VISTAS]
    if op["antes"] and op["despues"]:
        TEMPORAL.mkdir(parents=True, exist_ok=True)
        antes_despues(op["antes"], op["despues"], op["tema"] or "antes_despues", camaras)
        return
    propio = op["modelo"] is not None
    if propio:
        GLB = Path(op["modelo"]).resolve()
        RENDERS = RENDERS / (op["carpeta"] or GLB.stem)
    sha_antes = sha256(GLB)
    if not propio and sha_antes != SHA_GLB:
        raise SystemExit(f"[escena] el GLB no coincide: {sha_antes}")
    print(f"[escena] modelo {GLB} sha256 {sha_antes}", flush=True)
    revision = None
    if not propio and bpy.data.filepath and Path(bpy.data.filepath).resolve() == BLEND.resolve():
        escena = bpy.data.scenes["escena"]
    else:
        escena, revision = construir()
        if not propio:
            guardar_blend()
            print(f"[escena] guardado {BLEND}", flush=True)
    renders, comparaciones = [], []
    if not op["solo_blend"]:
        modos = op["modos"] or list(MODOS)
        renders = renderizar(escena, camaras, modos)
        if not op["sin_comparar"] and not propio:
            comparaciones = comparar(camaras, modos)
    if propio:
        if sha256(GLB) != sha_antes:
            raise SystemExit("[escena] el GLB cambio durante la ejecucion")
        print("[escena] listo", flush=True)
        return
    informe(escena, revision, sha_antes, renders, comparaciones)
    if sha256(GLB) != SHA_GLB:
        raise SystemExit("[escena] el GLB cambio durante la ejecucion")
    print("[escena] listo", flush=True)


principal()
