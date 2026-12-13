#!/usr/bin/env python3
"""Check a freshly built engine through the real frame transport on any desktop."""
import argparse
import json
import os
from pathlib import Path
import struct
import subprocess
import threading
import zlib

WIDTH, HEIGHT = 480, 300
HTML = """<!doctype html><meta charset="utf-8">
<style>
*{box-sizing:border-box}body{margin:0;padding:24px;color:#18362e;background:#f1f5f4;font:16px/24px sans-serif}
section{display:grid;grid-template-columns:repeat(auto-fit,minmax(180px,1fr));gap:16px}
article{padding:16px;background:white;height:88px;border-radius:12px}
h1{font-size:20px;margin:0 0 16px}label{display:flex;align-items:center;gap:12px}
input{width:24px;height:24px;margin:0;accent-color:#146653}
button{color:white;background:#146653;font:inherit;border:0;border-radius:8px;padding:8px 16px}
dialog{background:white;color:#18362e;width:260px;padding:20px;border-radius:12px;border:0}
dialog::backdrop{background:#10241f88}
</style>
<h1>Shipment review</h1>
<section><article><label><input id="filter" type="checkbox">Needs review</label></article>
<article id="count">8 orders</article><article><button id="review">Review</button></article></section>
<dialog id="modal">Dispatch this order?<p><button id="confirm">Dispatch</button></p></dialog>
<script>
const byId=id=>document.getElementById(id);
byId('filter').onchange=()=>byId('count').textContent=byId('filter').checked?'2 orders':'8 orders';
byId('review').onclick=()=>byId('modal').showModal();
byId('confirm').onclick=()=>{byId('modal').close();byId('count').textContent='1 order'};
window.sample=()=>{
  const boxes={};
  for(const id of ['filter','count','review','confirm']){
    const r=byId(id).getBoundingClientRect();
    boxes[id]=[r.x,r.y,r.width,r.height];
  }
  return {boxes,checked:byId('filter').checked,count:byId('count').textContent,open:!!byId('modal').open};
};
</script>"""


def save_png(path, pixels):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    stride = WIDTH * 4
    rows = b"".join(b"\0" + pixels[i:i+stride] for i in range(0, len(pixels), stride))
    header = struct.pack(">IIBBBBB", WIDTH, HEIGHT, 8, 6, 0, 0, 0)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
                     + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def exercise(child, output):
    def send(**command):
        child.stdin.write(json.dumps(command).encode() + b"\n")
        child.stdin.flush()

    def click(rect):
        x, y, width, height = rect
        if width <= 0 or height <= 0:
            raise RuntimeError(f"Missing control: {rect}")
        for event, flags in [(2, 1), (3, 0)]:
            send(pointer=[event, flags, x + width / 2, y + height / 2, 0, 0])
        send(pointer=[1, 0, 0, 0, 0, 0])

    last_paint = None

    def probe(name, expression):
        pixels = None
        send(script="console.log(JSON.stringify(" + expression + "))")
        while True:
            header = child.stdout.read(4)
            if len(header) != 4:
                raise RuntimeError(f"{name}: helper exited early ({child.poll()})")
            value, = struct.unpack("<I", header)
            length = value & 0x7fffffff
            if length > WIDTH * HEIGHT * 4:
                raise RuntimeError(f"{name}: invalid record size")
            data = child.stdout.read(length)
            if len(data) != length:
                raise RuntimeError(f"{name}: truncated record")
            if value >> 31:
                message = json.loads(data)["message"]
                return json.loads(message), pixels
            if length != WIDTH * HEIGHT * 4:
                raise RuntimeError(f"{name}: unexpected frame dimensions")
            pixels = data

    def sample(name, checked, count, opened):
        nonlocal last_paint
        pixels = None
        # The stream publishes pointer-down and pointer-up paints independently.
        # Wait for the expected state and the same complete image on two probes.
        for _ in range(40):
            previous = pixels
            state, frame = probe(name, "window.sample()")
            if frame is not None:
                pixels = frame
            # The JS worker can report the new state while a second copy of
            # the previous paint is still in the pipe. All steps here change
            # the UI. Do not accept the previous step's image as evidence.
            if pixels and previous == pixels and pixels != last_paint:
                current = (state["checked"], state["count"], state["open"])
                if current == (checked, count, opened):
                    last_paint = pixels
                    save_png(output / (name + ".png"), pixels)
                    print(name, state, flush=True)
                    return state["boxes"], pixels
        raise RuntimeError(f"{name}: state or paint did not settle: {state}")

    send(html=HTML, width=WIDTH, height=HEIGHT)
    boxes, initial = sample("initial", False, "8 orders", False)
    x, y, w, h = boxes["count"]
    if max(abs(a - b) for a, b in zip((x, y, w, h), (248, 64, 208, 88))) > 1:
        raise RuntimeError(f"Incorrect responsive grid: {boxes}")
    click(boxes["filter"])
    boxes, pixels = sample("filtered", True, "2 orders", False)
    x, y, _, _ = map(round, boxes["filter"])
    marks = [pixels[4*i:4*i+3] for row in range(y+4, y+20)
             for i in range(row * WIDTH + x+4, row * WIDTH + x+20)]
    if sum(min(rgb) > 200 for rgb in marks) < 10 or marks.count(b"\x14\x66\x53") < 60:
        raise RuntimeError("The checked box needs both the accent fill and a visible tick")
    click(boxes["review"])
    boxes, _ = sample("dialog", True, "2 orders", True)
    click(boxes["confirm"])
    sample("dispatched", True, "1 order", False)
    send(reset=True)
    _, reset = sample("reset", False, "8 orders", False)
    if initial != reset:
        raise RuntimeError("Reset changed the initial pixels")
    # Exercise actual style mutations between paints. A stored declaration
    # or updated state flag alone does not establish that the layout changed.
    send(script="""document.body.innerHTML = `
      <style>#tracks{display:grid;width:360px;grid-template-columns:repeat(3,1fr);
        grid-template-rows:40px 30px}#tracks.active{grid-template-rows:55px 30px}
        #tracks.lock{grid-template-columns:repeat(2,1fr)!important}
        #tracks.tall{grid-template-rows:80px!important}</style>
      <div id="tracks"><div>label</div><div>second</div><div>third</div></div>
      <div id="flow"><div style="height:16px;margin-bottom:16px;display:flex"></div><div id="wrap">
      <div id="key" style="margin-top:12px;display:flex;height:21px"></div></div></div>
      <div style="display:flex"><div id="item"><div style="height:16px;margin-bottom:16px"></div><div
        id="limited" style="height:40px"><div style="margin-top:12px;height:20px"></div></div></div><div id="peer"></div></div>`;
      window.tracks = document.getElementById('tracks');
      window.rect = id => document.getElementById(id).getBoundingClientRect();
      window.trackSize = () => { const r = document.querySelector('#tracks div').getBoundingClientRect();
        return [r.width,r.height]; };
      window.offsets = () => [rect('wrap').y-rect('flow').y,rect('key').y-rect('wrap').y];
    """)

    def check(expression, cases):
        for mutation, expected in cases:
            if mutation:
                send(script=mutation)
            actual, _ = probe(mutation or expression, expression)
            if actual != expected:
                raise RuntimeError(f"{expression} after {mutation}: {actual}, expected {expected}")

    check("window.trackSize()", [
        ("", [120, 40]),
        ("tracks.style.cssText=\"grid-template:'a b' 70px / 1fr 1fr\"", [180, 70]),
        ("tracks.className='tall'", [180, 80]),
        ("tracks.className=''", [180, 70]),
        ("tracks.style.cssText=''", [120, 40]),
        ("tracks.style.gridTemplateColumns='repeat(4,1fr)'", [90, 40]),
        ("tracks.className='active'", [90, 55]),
        ("tracks.style.gridTemplateRows='60px 30px'", [90, 60]),
        ("tracks.style.removeProperty('grid-template-columns')", [120, 60]),
        ("tracks.className='lock'", [180, 60]),
        ("tracks.style.setProperty('grid-template-columns','repeat(5,1fr)')", [180, 60]),
        ("tracks.className=''", [72, 60]),
        ("tracks.style.removeProperty('grid-template-rows')", [72, 40]),
        ("tracks.setAttribute('style','grid-template-columns:repeat(4,1fr)')", [90, 40]),
    ])
    check("window.offsets()", [
        ("", [32, 0]),
        ("byId('wrap').style.paddingTop='2px'", [32, 14]),
        ("byId('wrap').style.paddingTop='0';byId('flow').style.display='grid'", [32, 12]),
    ])
    check("[rect('item').height, rect('peer').height]", [
        ("", [72, 72]),
        ("byId('limited').style.height='';byId('limited').style.minHeight='44px'", [76, 76]),
    ])
    print("Grid track cascade and block margins passed", flush=True)
    # Check painted glyphs, not just the shared container. Red and blue H
    # glyphs should end on the same baseline regardless of run order.
    send(script="""document.body.innerHTML = `
      <style>.big{color:red;font:48px/1.5 sans-serif}
        .unit{color:blue;font:16px/1.5 sans-serif}</style>
      <div id="amount"><span class="big">H</span><span class="unit">H</span></div>
      <div id="price" style="text-align:center"><span class="unit">H</span><span class="big">H</span></div>
      <div><span class="big" id="large">H</span><span id="top-unit" style="vertical-align:top">
        <span class="unit">H</span></span></div>`""")
    for _ in range(40):
        boxes, pixels = probe("inline", "['amount','price'].map(id=>[rect(id).y,rect(id).height])")
        if not pixels or len(boxes) != 2:
            continue
        baselines = []
        for y, height in boxes:
            red = blue = None
            for row in range(max(0, round(y)), min(HEIGHT, round(y + height))):
                for i in range(4 * row * WIDTH, 4 * (row + 1) * WIDTH, 4):
                    if pixels[i] - pixels[i+2] > 160:
                        red = row
                    elif pixels[i+2] - pixels[i] > 160:
                        blue = row
            if red is not None and blue is not None:
                baselines.append((red, blue))
        if len(baselines) == 2:
            save_png(output / "inline.png", pixels)
            if any(abs(a - b) > 2 for a, b in baselines):
                raise RuntimeError(f"Mixed-size glyph baselines differ: {baselines}")
            print("Painted inline baselines", baselines, flush=True)
            break
    else:
        raise RuntimeError("Missing mixed-size glyphs")
    check("rect('top-unit').y - rect('large').y", [("", 0)])
    child.stdin.close()
    # Read through EOF in case the last probe also queued a paint.
    while child.stdout.read(65536):
        pass
    if child.wait() != 0:
        raise RuntimeError(f"Unexpected exit: {child.returncode}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=Path("target/frame-check"))
    parser.add_argument("--stream", type=Path, default=Path("target/debug/examples/stream" + (".exe" if os.name == "nt" else "")))
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with subprocess.Popen([str(args.stream.resolve())], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        timer = threading.Timer(45, child.kill)
        timer.start()
        try:
            exercise(child, args.output)
        finally:
            timer.cancel()
            if child.poll() is None:
                child.kill()


if __name__ == "__main__":
    main()
