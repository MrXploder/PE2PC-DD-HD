import contextlib
import io
import traceback
from pathlib import Path

import bpy

root = Path(__file__).resolve().parent
inbox, outbox, done = (root / name for name in ("inbox", "outbox", "done"))
for folder in (inbox, outbox, done):
    folder.mkdir(exist_ok=True)


def tick():
    for pending in sorted(inbox.glob("*.py")):
        script = done / pending.name
        pending.rename(script)
        output = io.StringIO()
        ok = True
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
            try:
                exec(compile(script.read_text(), script.name, "exec"), {"__name__": "__main__", "bpy": bpy})
            except BaseException:
                ok = False
                traceback.print_exc()
        partial = outbox / f"{script.stem}.tmp"
        partial.write_text(output.getvalue())
        partial.rename(outbox / f"{script.stem}.{'ok' if ok else 'err'}")
        for window in bpy.context.window_manager.windows:
            for area in window.screen.areas:
                area.tag_redraw()
    return 0.5


previous = bpy.app.driver_namespace.get("bridge")
if previous and bpy.app.timers.is_registered(previous):
    bpy.app.timers.unregister(previous)
bpy.app.driver_namespace["bridge"] = tick
bpy.app.timers.register(tick, persistent=True)
print(f"puente activo: {inbox}")
