#!/usr/bin/env python3
"""Build a deterministic, platform-specific WebScene frame transport archive."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import tempfile
import xml.etree.ElementTree as ET
import zipfile

from fetch_runtime import LIBRARIES, RIDS, install


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encode(value):
    return (json.dumps(value, sort_keys=True, separators=(",", ":")) + "\n").encode()


def native_metadata(package, rid, version, revision):
    """Check the build's declared provenance. This does not authenticate a publisher."""
    identifier = "WebScene.NativeEngine.Runtime." + rid
    names = package.namelist()
    spec = identifier + ".nuspec"
    if [name for name in names if name.lower().endswith(".nuspec")] != [spec]:
        raise ValueError("Missing or ambiguous native package specification")
    root = ET.fromstring(package.read(spec))
    metadata = root.findall("{*}metadata")
    if len(metadata) != 1:
        raise ValueError("Missing or ambiguous package metadata")
    for field, expected in (("id", identifier), ("version", version)):
        if [item.text for item in metadata[0].findall("{*}" + field)] != [expected]:
            raise ValueError(f"Unexpected native package {field}")
    repos = metadata[0].findall("{*}repository")
    if len(repos) != 1 or repos[0].get("commit") != revision:
        raise ValueError("Native package commit does not match the requested revision")

    # Keep notices outside the runtime mount. Flatten the package's licenses
    # directory using a reserved prefix, including optional codec notices.
    notices = {}
    seen = set()
    graphics = {}
    for name in names:
        if name == "LICENSE":
            dest = "native-LICENSE"
        elif name.startswith("licenses/graphics/") and not name.endswith("/"):
            entry = re.fullmatch(r"licenses/graphics/(angle|dawn)/([0-9a-f]{64})\.txt", name)
            relative = name.replace("licenses/graphics/", "licenses/", 1)
            if not entry or relative in graphics:
                raise ValueError("Invalid graphics notice")
            payload = package.read(name)
            if digest(payload) != entry.group(2):
                raise ValueError("Graphics notice checksum mismatch")
            graphics[relative] = payload
            continue
        elif name.startswith("licenses/") and not name.endswith("/"):
            if not re.fullmatch(r"licenses/[A-Za-z0-9][A-Za-z0-9_.-]*\.(txt|md)", name):
                raise ValueError("Unsupported native notice path")
            dest = "native-" + name.removeprefix("licenses/").replace("/", "-")
        else:
            continue
        if dest.lower() in seen:
            raise ValueError("Duplicate native notice")
        seen.add(dest.lower())
        notices[dest] = package.read(name)
    if not {"native-LICENSE", "native-V8-LICENSE.txt", "native-ICU-LICENSE.txt",
            "native-IXWebSocket-LICENSE.txt"} <= notices.keys():
        raise ValueError("Missing native runtime notices")
    manifest = f"runtimes/{rid}/native/webscene-graphics-runtime.json"
    if manifest in names or graphics:
        if names.count(manifest) != 1 or "native-graphics-notices.txt" in seen:
            raise ValueError("Missing or ambiguous graphics notices")
        references = json.loads(package.read(manifest)).get("licenses")
        components = {"dawn", "angle"} if rid == "win-x64" else {"dawn"}
        if (not isinstance(references, dict)
                or not all(isinstance(value, str) for value in references.values())
                or set(references.values()) != graphics.keys()
                or {path.split("/")[1] for path in graphics} != components):
            raise ValueError("Incomplete graphics notices")
        # A Windows package can contain hundreds of notices. Use a single
        # file to keep paths short and the host manifest under its 16 KiB cap.
        notices["native-graphics-NOTICES.txt"] = b"".join(
            b"===== " + path.encode() + b" =====\n" + payload + b"\n\n"
            for path, payload in sorted(graphics.items()))
    return notices


def pack(stream, engine, rid, version, revision, output, development=False):
    if rid not in RIDS or not re.fullmatch(r"[a-f0-9]{40}", revision):
        raise ValueError("Invalid target or source revision")
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:-[a-zA-Z0-9.-]+)?", version):
        raise ValueError("Invalid runtime version")
    if development and "-dev." not in version:
        raise ValueError("Loose libraries require an explicit -dev. version")
    library = LIBRARIES[rid.split("-")[0]]
    helper = "stream.exe" if rid.startswith("win-") else "stream"
    files = {helper: stream.read_bytes(), "LICENSE": (Path(__file__).resolve().parents[1] / "LICENSE").read_bytes()}
    if development:
        # A local no-snapshot build cannot be confused with a NuGet release.
        if engine.name != library:
            raise ValueError("Wrong library name for target")
        files[library] = engine.read_bytes()
        files["icudtl.dat"] = engine.with_name("icudtl.dat").read_bytes()
    else:
        # Read the same bytes we archive. This catches accidental build mixups,
        # not malicious claims. Only package binaries from a trusted build.
        marker = b"WebScene.FrameStream/1/"
        expected = marker + f"{rid}/{revision}\0".encode()
        if files[helper].count(marker) != 1 or expected not in files[helper]:
            raise ValueError("Missing, ambiguous or mismatched release stream identity")
        with tempfile.TemporaryDirectory() as folder, zipfile.ZipFile(engine) as package:
            files.update(native_metadata(package, rid, version, revision))
            verified = install(package, rid, version, Path(folder), local=True)
            files.update({p.name: p.read_bytes() for p in verified.parent.iterdir()})
    if not all(files.values()):
        raise ValueError("Empty frame runtime file")
    manifest = encode(dict(schema=1, protocol=1, rid=rid, version=version, revision=revision,
                           development=development, files={k: digest(v) for k, v in files.items()}))
    files["frame-runtime.json"] = manifest
    output.mkdir(parents=True, exist_ok=True)
    name = f"webscene-frames-{version}-{revision[:12]}-{rid}"
    archive = output / (name + ".zip")
    with zipfile.ZipFile(archive, "w") as bundle:
        for filename, data in sorted(files.items()):
            info = zipfile.ZipInfo(filename, date_time=(1980, 1, 1, 0, 0, 0))
            info.create_system = 3
            info.external_attr = (0o100755 if filename == helper else 0o100644) << 16
            bundle.writestr(info, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=6)
    identity = {"archive": archive.name, "archiveSha256": digest(archive.read_bytes()),
                "manifestSha256": digest(manifest)}
    archive.with_suffix(".json").write_bytes(encode(identity))
    return archive, identity


def unpack(archive, sha256, target):
    """Extract into a new directory only. Pin the archive digest from a trusted source."""
    if target.exists():
        raise FileExistsError(target)
    with archive.open("rb") as source:
        if digest(source.read()) != sha256:
            raise ValueError("Unexpected archive digest")
        with zipfile.ZipFile(source) as bundle:
            manifest = json.loads(bundle.read("frame-runtime.json"))
            names = set(manifest["files"]) | {"frame-runtime.json"}
            if sorted(names) != sorted(bundle.namelist()) or any(
                not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.-]*", name) for name in names
            ):
                raise ValueError("Invalid frame bundle entries")
            target.parent.mkdir(parents=True, exist_ok=True)
            with tempfile.TemporaryDirectory(dir=target.parent) as temp:
                root = Path(temp)
                for name in names:
                    data = bundle.read(name)
                    if name != "frame-runtime.json" and digest(data) != manifest["files"][name]:
                        raise ValueError(f"Invalid digest for {name}")
                    path = root / name
                    path.write_bytes(data)
                    path.chmod(0o755 if name in ("stream", "stream.exe") else 0o644)
                root.rename(target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    build = commands.add_parser("pack")
    build.add_argument("--rid", required=True, choices=sorted(RIDS))
    build.add_argument("--version", required=True)
    build.add_argument("--revision", required=True)
    build.add_argument("--stream", type=Path, required=True)
    build.add_argument("--output", type=Path, required=True)
    mode = build.add_mutually_exclusive_group(required=True)
    mode.add_argument("--package", type=Path)
    mode.add_argument("--development-library", type=Path)
    extract = commands.add_parser("unpack")
    extract.add_argument("archive", type=Path)
    extract.add_argument("--sha256", required=True)
    extract.add_argument("--target", type=Path, required=True)
    args = parser.parse_args()
    if args.command == "unpack":
        unpack(args.archive, args.sha256, args.target)
    else:
        _, identity = pack(args.stream, args.package or args.development_library, args.rid,
                           args.version, args.revision, args.output, args.development_library is not None)
        print(encode(identity).decode(), end="")


if __name__ == "__main__":
    main()
