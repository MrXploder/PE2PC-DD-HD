import argparse
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import zlib
from pathlib import Path

from compare_cases import compare


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def manifest(root):
    return {p.relative_to(root).as_posix(): digest(p) for p in sorted(root.rglob("*")) if p.is_file()}


def png(path, width, height, rows, color=0):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    header = struct.pack(">IIBBBBB", width, height, 8, color, 0, 0, 0)
    data = zlib.compress(b"".join(b"\0" + row for row in rows))
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", data) + chunk(b"IEND", b""))


def fixtures(root):
    dumps = root / "home/dumps"
    for depth, width in [(4, 256), (8, 128)]:
        stem = f"0123456789abcdef-{depth}bit"
        path = dumps / "textures-indexed" / f"{stem}.idx.png"
        rows = [bytes((x + y) % (1 << depth) for x in range(width)) for y in range(16)]
        png(path, width, 16, rows)
        path.with_suffix(".toml").write_text(
            f'format = "pe2pc-indexed-texture"\nversion = 1\nsheet = "0123456789abcdef"\ndepth = {depth}\n'
            f'native_width = {width}\nnative_height = 16\nwidth = {width}\nheight = 16\nlayout = "sheet-rows"\n'
        )
        if depth == 4:
            png(root / f"{stem}.png", 512, 32, [bytes(v * 17 for v in row for _ in range(2)) for row in rows for _ in range(2)])
            bad = root / "bad" / path.name
            png(bad, width, 16, [bytes([16]) * width] + rows[1:])
            shutil.copyfile(path.with_suffix(".toml"), bad.with_suffix(".toml"))
    short = root / "short" / path.name
    short.parent.mkdir()
    short.write_bytes(path.read_bytes()[:24])
    shutil.copyfile(path.with_suffix(".toml"), short.with_suffix(".toml"))
    for folder, scale in [(dumps, 1), (root / "mod", 2)]:
        for kind, w, h in [("textures", 64, 16), ("backgrounds", 320, 240)]:
            rows = [bytes((x // scale + y // scale) % 256 for x in range(w * scale)) for y in range(h * scale)]
            png(folder / kind / "0123456789abcdef.png", w * scale, h * scale, rows)
    (dumps / "textures/index.txt").write_text("0123456789abcdef synthetic test 15-bit rgb\n")
    native = bytearray(struct.pack("<HH", 320, 240))
    rows = []
    for y in range(1920):
        row = bytearray()
        for x in range(2560):
            red = (x + y // 11 + x // 128) % 16
            green = (y + x // 13 + y // 19) % 16
            row.extend((red * 16, green * 16, 8))
            if x % 8 == y % 8 == 0:
                native.extend(struct.pack("<H", red * 2 | green << 6 | 1024))
        rows.append(row)
    key = 0xcbf29ce484222325
    for byte in native:
        key = (key ^ byte) * 0x100000001b3 & 0xffffffffffffffff
    png(root / f"home/mods/test/backgrounds/{key:016x}.png", 2560, 1920, rows, 2)
    subprocess.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=15",
                    "-frames:v", "45", "-c:v", "libx264", "-threads", "1", "-bf", "0", "-g", "15",
                    "-pix_fmt", "yuv420p", "-an", str(root / "seek.mp4")], check=True)


def commands():
    sheet = "0123456789abcdef-4bit.idx.png"
    four = f"home/dumps/textures-indexed/{sheet}"
    eight = four.replace("4bit", "8bit")
    return [
        ("effects", "--pe-effects-check", 0, ""),
        ("screen", "--screen-effects-check", 0, ""),
        ("cold", "--screen-effects-check", 0, ""),
        ("seek", "--backdrop-seek-check seek.mp4 1 16 45 2 30 15 16", 0, ""),
        ("zero", "--backdrop-seek-check seek.mp4 0", 1, ""),
        ("indexed", f"--indexed-check {four} {eight}", 0, ""),
        ("invalid", "--indexed-check bad/0123456789abcdef-4bit.idx.png", 1, ""),
        ("truncated", f"--indexed-check short/{Path(eight).name}", 1, ""),
        ("scale", f"--indexed-scale {four} 8 scaled", 0, "scaled"),
        ("overflow", f"--indexed-scale {four} 9 scaled", 1, ""),
        ("convert", "--indexed-from-upscale 0123456789abcdef-4bit.png converted", 0, "converted"),
        ("roundtrip", f"--indexed-check scaled/{sheet} converted/{sheet}", 0, ""),
        ("prepare", "--upscale-prepare prepared", 0, "prepared"),
        ("finish", "--upscale-finish mod/textures finished", 0, "finished"),
        ("mod", "--mod-check mod report", 0, "report"),
        ("cache", "--build-rgba-cache mod cache", 0, "cache"),
    ]


def run(root, exe, runner, inputs):
    shutil.copytree(root.parent / "inputs", root)
    if manifest(root) != inputs:
        raise RuntimeError("Copia de entradas distinta")
    shutil.copyfile(exe, root / "pe2.exe")
    revision = digest(exe)
    (root / "tmp").mkdir()
    batch = ["@echo off", "set PE2_HOME=%CD%\\home", "set PE2_MEMCARD1=%CD%\\home\\case.mcr",
             "set TEMP=%CD%\\tmp", "set TMP=%TEMP%", "set PE2_SCALE=8", "set PE2_MODERN_PE=1"]
    for name, args, _, _ in commands():
        batch += [f"set PE2_MODS={int(name == 'cold')}", f"pe2.exe {args} >{name}.log 2>&1",
                  f">{name}.rc echo %errorlevel%"]
        if name == "scale":
            batch += ["mkdir before", "copy /y scaled\\* before\\ > copy.log"]
    batch.append("exit /b 0")
    (root / "run.cmd").write_bytes(("\r\n".join(batch) + "\r\n").encode("ascii"))
    env = {k: v for k, v in os.environ.items() if not k.startswith("PE2_")}
    env["TMPDIR"] = str(root / "tmp")
    with (root / "runner.log").open("xb") as log:
        subprocess.run([runner, "cmd.exe", "/d", "/c", "run.cmd"], cwd=root, env=env,
                       stdout=log, stderr=subprocess.STDOUT, check=True, timeout=180)
    if digest(root / "pe2.exe") != revision:
        raise RuntimeError("Ejecutable alterado")
    for path, sha in inputs.items():
        if digest(root / path) != sha:
            raise RuntimeError(f"Entrada alterada: {path}")


def result(root, name, args, expected, folder, inputs):
    output = (root / f"{name}.log").read_text(errors="replace")
    code = int((root / f"{name}.rc").read_text().strip())
    files = manifest(root / folder) if folder else {}
    fields = {"exit": code, "files": files}
    ok = code == expected and (not folder or bool(files))
    if folder:
        ok &= len(files) == {"scale": 2, "convert": 2, "prepare": 1, "finish": 1, "mod": 3, "cache": 2}[name]
    if name in ("indexed", "roundtrip"):
        values = re.findall(r"(\d+)-bit, (\d+)x(\d+) texels, (\d+)x(\d+) \((\d+)x\)", output)
        fields["sheets"] = [list(map(int, row)) for row in values]
        if name == "indexed":
            ok &= fields["sheets"] == [[4, 256, 16, 256, 16, 1], [8, 128, 16, 128, 16, 1]]
        else:
            ok &= fields["sheets"] == [[4, 256, 16, 2048, 128, 8], [4, 256, 16, 512, 32, 2]]
    elif name == "effects":
        values = re.findall(r"kind=(\d+) changed=(\d+) brighter=(\d+) darker=(\d+)", output)
        fields["counts"] = [list(map(int, row)) for row in values]
        ok &= [row[0] for row in fields["counts"]] == list(range(1, 19))
    elif name in ("screen", "cold"):
        values = re.findall(r"(\d+)x(\d+) source_y=(\d+) negative=(true|false) verified (\d+) RGB", output)
        fields["crops"] = [[int(w), int(h), int(y), n == "true", int(count)] for w, h, y, n, count in values]
        ok &= len(values) == (11 if name == "cold" else 10)
        ok &= all(w * h == count for w, h, _, _, count in fields["crops"])
    elif name == "seek":
        values = re.findall(r"frame=(\d+) exact=true seek=(\d+)ms", output)
        fields["frames"] = [int(frame) for frame, _ in values]
        ok &= fields["frames"] == [1, 16, 45, 2, 30, 15, 16]
        with (root / "seek.timing.jsonl").open("x") as timing:
            for frame, ms in values:
                print(json.dumps(dict(seq=1, frame=int(frame), ms=int(ms))), file=timing)
    elif name == "cache":
        for kind, width, height in [("backgrounds", 640, 480), ("textures", 128, 32)]:
            data = (root / folder / kind / "0123456789abcdef.rgba").read_bytes()
            ok &= data[:8] == struct.pack("<II", width, height) and len(data) == 8 + width * height * 4
    elif name == "overflow":
        fields["preserved"] = manifest(root / "before") == manifest(root / "scaled")
        ok &= fields["preserved"]
    header = dict(type="case", version=1, name=name, revision=digest(root / "pe2.exe"), architecture="i686",
                  config=dict(scale=8, modern_pe=True, mods=name == "cold"), seed=0,
                  inputs=[args, inputs])
    end = dict(type="end", count=1, status="ok" if ok else "fail")
    if not ok:
        end["reason"] = "resultado inesperado o incompleto"
    with (root / f"{name}.jsonl").open("x") as log:
        for row in (header, dict(type="state", seq=1, name=name, fields=fields), end):
            print(json.dumps(row), file=log)
    return ok


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("a", type=Path)
    parser.add_argument("b", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    if digest(args.a) == digest(args.b):
        parser.error("las dos referencias son idénticas")
    out = args.out.resolve()
    out.mkdir(parents=True)
    fixtures(out / "inputs")
    inputs = manifest(out / "inputs")
    runner = out / "src/tools/pe2-test-proton"
    runner.parent.mkdir(parents=True)
    shutil.copy(Path(__file__).with_name(runner.name), runner)
    failed = False
    for label, exe in [("A", args.a), ("B", args.b)]:
        print(label, digest(exe), flush=True)
        run(out / label, exe, runner, inputs)
        for command in commands():
            if not result(out / label, *command, inputs):
                failed = True
                print(label, command[0], "falló", flush=True)
    for name, *_ in commands():
        code, message = compare(out / "A" / f"{name}.jsonl", out / "B" / f"{name}.jsonl")
        print(name, message)
        failed |= code != 0
    raise SystemExit(int(failed))


if __name__ == "__main__":
    main()
