import argparse
import json
import select
import signal
import subprocess
import tempfile
import time
from pathlib import Path


SRC = Path(__file__).resolve().parents[2]
MAIN = SRC / "decomp/src/main"
UNUSED = """
    CdControl CdControlB CdControlF CdFlush CdGetSector CdIntToPos CdMode CdPosToInt
    CdReadyCallback CdReset CdStatus CdSync CdSyncCallback ClearImage ClearOTagR CloseEvent
    DecDCTReset DisableEvent DrawOTag DrawSync EnableEvent EnterCriticalSection
    ExitCriticalSection GetRCnt GsWSMATRIX InitGeom LoadImage OpenEvent PutDispEnv PutDrawEnv
    ResetGraph ResetRCnt SetRCnt SpuInit SpuIsTransferCompleted SpuSetIRQAddr
    SpuSetTransferCallback SpuSetTransferStartAddr SpuWrite StClearRing StUnSetRing StartRCnt
    StopRCnt VSyncCallback actorRenderResetLists asyncCbCancel asyncCbEnqueue asyncCbReset
    audioTickInitPlayback cdCmdResetState displayConfigureFramebuffers gAkropolisStageImageSlots
    gFsImageWorkspace gFsSectorBuffers gGameDebugState gGameSession gGpuTaskOrderingTables
    gMapDryfieldFullImageSlots gMapDryfieldImageSlots gMapNeoArkImageSlotsByArea
    gMapShelterImageSlotsByArea gSndLoadState gfxResetDefaultLights memFillBytes memInitHeaps
    midiInitSystem pc_trace_enabled pc_upload_effect_background pcgte_write_ctrl sndEvtReset
    sndLoadProcessSector sndOutputSetStereo sndScriptInitSystem sndVolumeSetReducedMode
    spuAllocVoice spuDisableVoiceReverb spuGetVoiceKeyStatus spuGetVoiceRef spuInitReverb
    spuInitVoices spuKeyOnStreamVoice spuResetCommonOutput spuSetVoiceCallback spuSetVoiceRange
    spuTickReverbWarmup streamPresentMovieFrame streamReadSceneImageSector streamSetSceneError
    taskResetDefaultList taskSpawn
""".split()


def build(binary):
    command = [
        "clang", "-m32", "-fuse-ld=lld", "-nostdlib", "-no-pie",
        "-ffunction-sections", "-fdata-sections", "-Wl,--gc-sections",
        "-Wl,--dynamic-linker=/lib/ld-linux.so.2", "-L/usr/lib32", "/usr/lib32/crt1.o", "-lc",
        "-Wno-gnu-folding-constant", "-Wno-sizeof-array-div",
        "-funsigned-char", "-fwrapv", "-fno-strict-aliasing", "-fno-builtin",
        "-D_LANGUAGE_C", "-DPC_PORT", "-Dsection(x)=",
        "-Iport/include", "-Idecomp/include", "-Iport/include/psyq",
        "-Idecomp/include/decomp", "-Idecomp/src", "-Idecomp/src/main",
        "port/tests/stream_test.c", MAIN / "boot.c", MAIN / "sndbank.c", "-o", binary,
    ]
    command.extend(f"-Wl,--defsym={symbol}=unexpected_call" for symbol in UNUSED)
    subprocess.run(command, cwd=SRC, check=True)


def queue(binary):
    output = subprocess.check_output([binary, "q"], text=True, timeout=3)
    events = []
    for line in output.splitlines():
        name, *values = line.split()
        if name == "empty" and not values:
            events.append(("queueEmpty", {}))
            continue
        sector, *result = map(int, values)
        data = {"sector": sector}
        if result:
            data["result" if name == "pollFn" else "cancelPending"] = result[0]
        events.append((name, data))
    expected = [
        ("pollFn", {"sector": 10, "result": 0}),
        ("pollFn", {"sector": 10, "result": -1}),
        ("doneFn", {"sector": 10}),
        ("pollFn", {"sector": 20, "result": 0}),
        ("cancelFn", {"sector": 20, "cancelPending": 1}),
        ("cancelFn", {"sector": 20, "cancelPending": 0}),
        ("pollFn", {"sector": 40, "result": 0}),
        ("pollFn", {"sector": 40, "result": -1}),
        ("pollFn", {"sector": 50, "result": 0}),
        ("queueEmpty", {}),
    ]
    if events != expected:
        raise RuntimeError(f"Secuencia inesperada de callbacks: {events}")
    return events


def receive(process, timeout):
    if not select.select([process.stdout], [], [], timeout)[0]:
        return None
    line = process.stdout.readline()
    if not line:
        raise RuntimeError(f"Salida prematura del banco ({process.wait(timeout=1)})")
    code, step = line.decode().split()
    return code, int(step)


def reset(binary, scenario, inputs, stalled):
    events = {"VBlank": ("V", signal.SIGUSR1), "readDone": ("R", signal.SIGUSR2)}
    with subprocess.Popen([binary, scenario], stdout=subprocess.PIPE, bufsize=0) as process:
        try:
            start = receive(process, 3)
            if start != ("S", 4 if scenario == "i" else 0):
                raise RuntimeError(f"Estado inicial inesperado: {start}")
            yield "SetDispMask", {"stopStep": start[1]}
            for index, event in enumerate(inputs, 1):
                code, interrupt = events[event]
                deadline = time.monotonic() + 3
                while time.monotonic() < deadline:
                    process.send_signal(interrupt)
                    reply = receive(process, max(0, deadline - time.monotonic()))
                    if reply is None:
                        raise RuntimeError(f"Sin avance al inyectar {event} #{index}")
                    if reply[0] != "P":
                        break
                    time.sleep(0.001)
                else:
                    raise RuntimeError(f"Sin avance al inyectar {event} #{index}")
                expected = 0
                if scenario == "f":
                    expected = 1 if index <= 32 else 2 if index == 33 else 4
                elif index == 4 and not stalled:
                    expected = 4
                if reply != (code, expected):
                    raise RuntimeError(f"Estado inesperado tras {event} #{index}: {reply}")
                yield event, {"stopStep": reply[1]}
            if stalled:
                if receive(process, 0.2) is not None or process.poll() is not None:
                    raise RuntimeError("Se completó el reinicio sin fin de lectura")
                yield "watchdog", {"lastEvent": inputs[-1], "index": len(inputs), "stopStep": 0}
            else:
                if receive(process, 3) != ("C", 4) or process.wait(timeout=3) != 0:
                    raise RuntimeError("ResetCallback no recibió CD_AUDIO_STOP_STEP_DONE")
                yield "ResetCallback", {"stopStep": 4}
        finally:
            if process.poll() is None:
                process.kill()


def record(directory, name, revision, inputs, events):
    rows = [dict(type="case", version=1, name=name, revision=revision,
                 architecture="i686", config={}, seed=0x504532, inputs=inputs)]
    for seq, (event, data) in enumerate(events, 1):
        rows.append(dict(type="event", seq=seq, name=event, data=data))
    rows.append(dict(type="end", count=len(rows) - 1, status="ok"))
    path = directory / f"{name}.jsonl"
    with path.open("x", encoding="utf-8") as output:
        for row in rows:
            output.write(json.dumps(row) + "\n")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=SRC, text=True).strip()
    args.directory.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as temp:
        binary = Path(temp) / "stream_test"
        build(binary)
        record(args.directory, "cdstream_queue", revision, [10, 20, 30, 40, 50], queue(binary))
        for name, scenario, inputs in [
            ("audio_idle", "i", []),
            ("audio_immediate", "c", []),
            ("audio_fade", "f", ["VBlank"] * 34),
            ("audio_opening", "r", ["VBlank", "VBlank", "readDone", "VBlank"]),
            ("audio_missing_read", "r", ["VBlank"] * 4),
        ]:
            events = reset(binary, scenario, inputs, name == "audio_missing_read")
            record(args.directory, name, revision, inputs, events)


if __name__ == "__main__":
    main()
