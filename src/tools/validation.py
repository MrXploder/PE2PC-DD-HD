import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from compare_cases import compare, read
from reference_cases import commands

SRC = Path(__file__).resolve().parents[1]
ROOT = SRC.parent
CASES = (
    "memory", "tmd_source", "modules", "irq", "gte", "memcard",
    "cdstream_queue", "audio_idle", "audio_immediate", "audio_fade", "audio_opening", "audio_missing_read",
)
RESOURCES = {
    "PE2_TEST_PORCH": "porch_rejects_bright_tiles",
    "PE2_TEST_FLOOR": "measured_car_positions",
    "PE2_TEST_STREET": "restored_street_plate",
    "PE2_TEST_SURFACE_GLB": "local_surface_pose",
    "PE2_TEST_WEATHER": "scene_on_vulkan (imagen)",
}
RUNNER = "CARGO_TARGET_I686_PC_WINDOWS_MSVC_RUNNER"


def run(out, name, env, *command):
    cmd = list(map(str, command))
    log = out / f"{name}.log"
    print(f"== {name} | {shlex.join(cmd)}", flush=True)
    with log.open("x") as output:
        result = subprocess.run(cmd, cwd=SRC, env=env, stdout=output, stderr=subprocess.STDOUT)
    text = log.read_text(errors="replace")
    if result.returncode:
        print(text, file=sys.stderr)
        raise SystemExit(f"Falló {name} ({result.returncode}). Registro en {log}")
    for line in text.splitlines():
        if line.startswith(("test result:", "Ran ", "OK", "604/", "offscreen:", "clouds:")):
            print(line)
    return text


def verify(directory, names, previous=None):
    for name in names:
        path = directory / f"{name}.jsonl"
        try:
            rows = read(path)
        except (ValueError, OSError) as error:
            raise SystemExit(f"Registro inválido en {path} ({error})") from error
        if rows[0]["name"] != name or len(rows) < 3 or rows[-1]["status"] != "ok":
            raise SystemExit(f"Registro incompleto o fallido en {path}")
        if previous:
            code, message = compare(previous / path.name, path)
            if code:
                raise SystemExit(f"{name} {message}")
        print(f"{name} {'coincide' if previous else 'verificado'}")


def omit(out, message):
    print(message)
    with (out / "omisiones.log").open("a", encoding="utf-8") as log:
        print(message, file=log)


def resources(out, extended):
    settings = {}
    for key, test in RESOURCES.items():
        value = os.environ.get(key) if extended else None
        if value:
            if value[:2].lower() == "z:":
                value = value[2:].replace("\\", "/")
            path = ROOT / value
            if path.is_file():
                settings[key] = f"Z:{path.resolve()}"
                continue
            omit(out, f"OMITIDA {test} ({key} apunta a un archivo ausente en {path})")
            continue
        reason = f"falta {key}" if extended else "requiere --extended"
        omit(out, f"OMITIDA {test} ({reason})")
    if extended and (os.environ.get("PE2_TEST_VULKAN") == "1" or "PE2_TEST_WEATHER" in settings):
        settings["PE2_TEST_VULKAN"] = "1"
    else:
        reason = "falta PE2_TEST_VULKAN=1" if extended else "requiere --extended"
        omit(out, f"OMITIDA scene_on_vulkan ({reason})")
    return settings


def references(out, env, args):
    a = ROOT / (args.a or "pe2.exe")
    b = ROOT / (args.b or ".local-codex/fase0/B-release.exe")
    missing = [f"{label} ({path})" for label, path in [("A", a), ("B", b)] if not path.is_file()]
    if not shutil.which("ffmpeg"):
        missing.append("FFmpeg con libx264")
    elif not missing:
        encoders = run(out, "ffmpeg", env, "ffmpeg", "-v", "error", "-encoders")
        if not re.search(r"\blibx264\b", encoders):
            missing.append("codificador libx264 de FFmpeg")
    if missing:
        omit(out, f"OMITIDOS los 16 casos externos A/B. Falta {', '.join(missing)}")
        return
    directory = out / "externos"
    run(out, "externos", env, sys.executable, "-B", "tools/reference_cases.py", a, b, directory)
    names = [name for name, *_ in commands()]
    verify(directory / "A", names)
    verify(directory / "B", names)


def validate(args):
    parent = ROOT / ".local-codex"
    parent.mkdir(exist_ok=True)
    out = Path(tempfile.mkdtemp(prefix="validacion.", dir=parent))
    print(f"Registros en {out}", flush=True)
    env = {key: value for key, value in os.environ.items() if not key.startswith("PE2_")}
    env.update(PE2_SNAPSHOT="1", PYTHONDONTWRITEBYTECODE="1")
    env.pop("RECOMPLAUNCHER_DATA", None)
    env.pop("CARGO_TARGET_DIR", None)
    if env.get(RUNNER, "pe2-test-proton") == "pe2-test-proton":
        runner = out / "src/tools/pe2-test-proton"
        runner.parent.mkdir(parents=True)
        shutil.copy(SRC / "tools/pe2-test-proton", runner)
        env[RUNNER] = str(runner)
    settings = resources(out, args.extended)
    omit(out, "PENDIENTES los recorridos con discos, revisión visual, audio real y lectura cruzada de partidas")
    python = [sys.executable, "-B"]
    cargo = ["cargo", "test", "--release", "--locked", "--offline", "-p"]
    for attempt in range(1, 3 if args.extended else 2):
        directory = out / str(attempt)
        home = directory / "home"
        tmp = directory / "tmp"
        home.mkdir(parents=True)
        tmp.mkdir()
        env.update(PE2_HOME=f"Z:{home}", PE2_MEMCARD1=f"Z:{home}/test.mcr", PE2_CASE_DIR=f"Z:{directory}",
                   TMPDIR=str(tmp), TMP=str(tmp), TEMP=str(tmp))
        if attempt == 1:
            run(out, "units", env, *python, "tools/gen_units.py")
            probe = run(out, "probe", env, *python, "tools/probe_units.py", "--show", "5")
            if "604/604 units compile" not in probe.splitlines():
                raise SystemExit("Se esperaban 604 unidades compiladas")
            tests = run(out, "python", env, *python, "-m", "unittest", "discover", "-s", "tools", "-v")
            if not re.search(r"Ran [1-9]\d* tests? in ", tests):
                raise SystemExit("No se ejecutaron pruebas de herramientas")
            run(out, "library", env, *python, "tools/build_game.py")
            if args.check:
                run(out, "format", env, "cargo", "fmt", "--all", "--check")
                run(out, "clippy", env, "cargo", "clippy", "--release", "--offline", "--locked", "-p", "pe2-host", "--tests")
            imported = run(out, "import", env, *cargo, "pe2-lang-import")
            if not re.search(r"test result: ok. [1-9]\d* passed", imported):
                raise SystemExit("No se ejecutaron pruebas de pe2-lang-import")
        host = run(out, f"host-{attempt}", {**env, **settings}, *cargo, "pe2-host", "--", "--show-output")
        for key in settings:
            test = RESOURCES.get(key, "scene_on_vulkan").split()[0]
            if f"{test} ... ok" not in host:
                raise SystemExit(f"Falta el resultado de {test}")
        if "PE2_TEST_VULKAN" in settings and "offscreen:" not in host:
            raise SystemExit("Falta la confirmación del dispositivo Vulkan")
        if "PE2_TEST_WEATHER" in settings and "clouds:" not in host:
            raise SystemExit("Falta el resultado de la imagen de Vulkan")
        run(out, f"stream-{attempt}", env, *python, "port/tests/stream_cases.py", directory)
        verify(directory, CASES, out / "1" if attempt == 2 else None)
    if args.extended:
        references(out, env, args)
    else:
        omit(out, "OMITIDOS la repetición y los 16 casos externos A/B (requieren --extended)")
