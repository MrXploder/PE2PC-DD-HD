import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile

from compare_cases import replay

ROOT = Path(__file__).resolve().parents[2]


def digest(path):
    result = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1048576), b""):
            result.update(chunk)
    return result.hexdigest()


def configuration(source, record):
    value = "record_input = " + ("true" if record else "false")
    section = re.search(r"(?ms)^\[debug\][ \t]*(?:#[^\n]*)?\n(.*?)(?=^\[|\Z)", source)
    if not section:
        return source + "\n[debug]\n" + value + "\n"
    body = re.sub(r"(?m)^[ \t]*record_input\s*=.*$", "", section[1])
    return source[:section.start(1)] + value + "\n" + body + source[section.end(1):]


def inspect(folder):
    paths = list(folder.glob("*.txt"))
    if len(paths) != 1:
        raise ValueError("se esperaba una sola grabación")
    path = paths[0]
    rows = path.read_text().splitlines()
    if len(rows) < 4 or rows[0] != "# pe2 input recording 1" or not re.fullmatch(r"# options [0-9]+", rows[1]):
        raise ValueError("cabecera de grabación inválida")
    card = path.with_suffix(".mcd")
    card_hash = None
    if rows[2] != "# card none":
        if rows[2] != "# card " + card.name or card.stat().st_size != 131072:
            raise ValueError("tarjeta inicial inválida")
        card_hash = digest(card)
    end = changes = places = 0
    last = (0, 0)
    for line, row in enumerate(rows[3:], 4):
        if re.fullmatch(r"p \d+ -?\d+ -?\d+ -?\d+", row):
            places += 1
        elif re.fullmatch(r"t \d+ \d+", row):
            continue
        elif re.fullmatch(r"\d+", row):
            end = max(end, int(row))
        elif re.fullmatch(r"\d+ \d+ [A-Fa-f0-9]{4} [01] [A-Fa-f0-9]{8}", row):
            current = tuple(map(int, row.split()[:2]))
            if current < last:
                raise ValueError(f"controles desordenados en línea {line}")
            last = current
            changes += 1
            end = max(end, current[0])
        else:
            raise ValueError(f"grabación inválida en línea {line}")
    if not end or not changes:
        raise ValueError("grabación sin recorrido")
    return path, dict(input=digest(path), card=card_hash, changes=changes, end=end, places=places)


def windows(path):
    return "Z:" + str(path.absolute())


def launch(run, recording, timeout):
    runner = run / "src/tools/pe2-test-proton"
    runner.parent.mkdir(parents=True)
    shutil.copy(ROOT / "src/tools/pe2-test-proton", runner)
    home = run / "home"
    env = {k: v for k, v in os.environ.items() if not k.startswith("PE2_")}
    env.update(PE2_HOME=windows(home), PE2_MEMCARD1=windows(home / "card.mcd"),
               PE2_SCALE="8", PE2_MODS=str(int((home / "mods").is_dir())),
               PE2_MODEL_DUMP="0", PE2_MODEL_DEPTH="1", PE2_MODEL_LIGHT="pixel")
    if recording:
        env.update(PE2_REPLAY=windows(recording), PE2_REPLAY_EXIT="1", PE2_REPLAY_PAUSE="0")
    args = [runner, run / "pe2.exe", windows(ROOT / "disk/1.chd"), windows(ROOT / "disk/2.chd")]
    with (run / "session.log").open("wb") as log:
        with subprocess.Popen(args, env=env, cwd=run, stdout=log, stderr=subprocess.STDOUT,
                              start_new_session=True) as process:
            try:
                return process.wait(timeout=timeout)
            except (subprocess.TimeoutExpired, KeyboardInterrupt):
                os.killpg(process.pid, signal.SIGKILL)
                raise


def session(folder, exe, record=False, card=None, mods=False, timeout=600):
    folder = folder.resolve()
    if record:
        folder.mkdir(parents=True)
        (folder / "pe2.toml").write_bytes((ROOT / "data/pe2.toml").read_bytes())
        if mods:
            shutil.copytree(ROOT / "data/mods", folder / "mods")
        recording = None
        initial = digest(card) if card else None
    else:
        recording, info = inspect(folder / "inputs")
        expected = json.loads((folder / "session.json").read_text())
        if info != expected["recording"]:
            raise ValueError("cambiaron los controles o la tarjeta inicial")
    config = folder / "pe2.toml"
    assets = folder / "mods"
    profile = dict(config=digest(config), mods={str(p.relative_to(assets)): digest(p)
                   for p in sorted(assets.rglob("*")) if p.is_file()} if assets.is_dir() else None)
    if not record and profile != expected["profile"]:
        raise ValueError("cambió el perfil de la grabación")
    run = Path(tempfile.mkdtemp(dir=folder, prefix="record-" if record else "replay-"))
    print(run, flush=True)
    home = run / "home"
    home.mkdir()
    shutil.copy(exe, run / "pe2.exe")
    binary = digest(run / "pe2.exe")
    (run / "sha256").write_text(binary + "\n")
    (home / "pe2.toml").write_text(configuration(config.read_text(), record))
    if card:
        shutil.copyfile(card, home / "card.mcd")
    if assets.is_dir():
        shutil.copytree(assets, home / "mods")
    if launch(run, recording, None if record else timeout):
        raise ValueError(f"falló el programa, revisar {run / 'session.log'}")
    if record:
        source, info = inspect(home / "recordings")
        if info["card"] != initial:
            raise ValueError("la tarjeta grabada no coincide con la inicial")
        inputs = folder / "inputs"
        inputs.mkdir()
        shutil.copyfile(source, inputs / source.name)
        if initial:
            shutil.copyfile(source.with_suffix(".mcd"), inputs / source.with_suffix(".mcd").name)
        manifest = dict(recording=info, profile=profile, exe=binary)
        (folder / "session.json").write_text(json.dumps(manifest, indent=2) + "\n")
        return 0, f"grabación guardada en {folder}"
    log = run / "session.log"
    code, message = replay(log)
    if code:
        return code, message
    text = log.read_text(errors="replace")
    start = f"({info['changes']} changes over {info['end']} updates)"
    if not any("pe2: replay: " in line and start in line for line in text.splitlines()):
        return 2, "no se confirmó el inicio de la grabación"
    if re.findall(r"pe2: replay: done at update (\d+)", text) != [str(info["end"])]:
        return 2, "final distinto del grabado"
    timing = re.search(r"pe2: replay: update \d+ came after .*", text)
    if timing:
        return 1, timing[0]
    return 0, message + f", {info['places']} posiciones grabadas"


def main():
    parser = argparse.ArgumentParser()
    actions = parser.add_subparsers(required=True)
    for action in ("record", "replay"):
        sub = actions.add_parser(action)
        sub.set_defaults(record=action == "record")
        sub.add_argument("folder", type=Path)
        sub.add_argument("--exe", type=Path, default=ROOT / "pe2.exe")
        if action == "record":
            sub.add_argument("--card", type=Path)
            sub.add_argument("--mods", action="store_true")
        else:
            sub.add_argument("--timeout", type=int, default=600)
    try:
        code, message = session(**vars(parser.parse_args()))
    except (OSError, ValueError, KeyError, subprocess.TimeoutExpired) as error:
        print(error, file=sys.stderr)
        return 2
    print(message)
    return code


if __name__ == "__main__":
    sys.exit(main())
