#!/usr/bin/env python3
"""Exercise the actual stream process and its watchdog with a desktop runtime."""
import argparse
import asyncio
import json
import os
from pathlib import Path
import struct
import time

SIZE = 64
OPEN = {
    "width": SIZE,
    "height": SIZE,
    "html": '<!doctype html><body style="margin:0"><div id="tile" style="width:64px;height:64px;background:#204060"></div>',
}
TIMEOUT = 15  # seconds, see supervise() in examples/stream.rs


async def send(child, command):
    child.stdin.write(json.dumps(command).encode() + b"\n")
    await child.stdin.drain()


async def wait_for_paint(child, color):
    while True:
        header, = struct.unpack("<I", await child.stdout.readexactly(4))
        length = header & 0x7FFFFFFF
        if length > 65536:
            raise RuntimeError(f"Unexpected record size: {length}")
        data = await child.stdout.readexactly(length)
        if header >> 31:
            continue
        if length != SIZE * SIZE * 4:
            raise RuntimeError(f"Unexpected paint size: {length}")
        if data[:4] == color:
            return data


async def exercise(child, stall):
    await send(child, OPEN)
    initial = await wait_for_paint(child, bytes.fromhex("204060ff"))
    start = time.monotonic()
    if stall:
        # Keep the JS thread busy longer than the deadline. The expression
        # terminates on its own even if the watchdog regresses.
        await send(child, {"script": "const end = Date.now()+30000; while(Date.now()<end){}"})
        # Drain to EOF so a blocked stdout cannot masquerade as a JS stall.
        while await child.stdout.read(65536):
            pass
        status = await child.wait()
        elapsed = time.monotonic() - start
        if status != 124 or not TIMEOUT - 1 <= elapsed < TIMEOUT + 6:
            raise RuntimeError(f"Stalled worker exited with {status} after {elapsed:.2f}s")
        print(f"Stopped stalled worker after {elapsed:.2f}s", flush=True)
    else:
        # An idle document has no messages or new pixels for a full deadline.
        await asyncio.sleep(TIMEOUT + 2)
        await send(child, {"script": "document.getElementById('tile').style.background='#906030'"})
        await wait_for_paint(child, bytes.fromhex("906030ff"))
        await send(child, {"reset": True})
        if await wait_for_paint(child, bytes.fromhex("204060ff")) != initial:
            raise RuntimeError("Reset did not reproduce the original paint")
        child.stdin.close()
        while await child.stdout.read(65536):
            pass
        if await child.wait() != 0:
            raise RuntimeError(f"Idle worker exited with {child.returncode}")
        print("Idle worker repainted, reset and exited on EOF", flush=True)


async def check(stream, stall):
    child = await asyncio.create_subprocess_exec(
        str(stream.resolve()), stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE
    )
    try:
        await asyncio.wait_for(exercise(child, stall), timeout=TIMEOUT + 15)
    finally:
        if child.returncode is None:
            try:
                child.kill()
            except ProcessLookupError:
                pass
            await child.communicate()


async def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stream", type=Path, default=Path("target/debug/examples/stream" + (".exe" if os.name == "nt" else "")))
    stream = parser.parse_args().stream
    # Always wait for both processes, including when one fails.
    for result in await asyncio.gather(check(stream, False), check(stream, True), return_exceptions=True):
        if isinstance(result, BaseException):
            raise result


if __name__ == "__main__":
    asyncio.run(main())
