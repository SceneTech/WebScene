#!/usr/bin/env python3
"""Verify a native runtime from NuGet or a local build and print its library path."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import platform
import urllib.request
import zipfile

VERSION = "1.0.37"
LIBRARIES = {
    "osx": "libwebscene_native_engine.dylib",
    "linux": "libwebscene_native_engine.so",
    "win": "webscene_native_engine.dll",
}
RIDS = {f"{system}-{arch}" for system in LIBRARIES for arch in ("arm64", "x64")}
GRAPHICS = {
    "osx-arm64": {"libwebgpu_dawn.dylib"},
    "win-x64": {"webgpu_dawn.dll", "libEGL.dll", "libGLESv2.dll", "d3dcompiler_47.dll"},
}


def graphics_assets(archive, prefix, rid):
    """Keep the adjacent libraries staged by eng/graphics/stage-runtime.py."""
    manifest = "webscene-graphics-runtime.json"
    names = archive.namelist()
    adjacent = {name[len(prefix):] for name in names if name.startswith(prefix)}
    included = adjacent & set().union(*GRAPHICS.values())
    if not included and manifest not in adjacent:
        return {}  # CPU-only packages, including the original baseline.
    expected = GRAPHICS.get(rid)
    if not expected or included != expected or names.count(prefix + manifest) != 1:
        raise ValueError(f"Invalid graphics assets for {rid}")
    raw = archive.read(prefix + manifest)
    data = json.loads(raw)
    libraries = data.get("libraries")
    if (data.get("schemaVersion") != 1 or data.get("rid") != rid
            or not isinstance(libraries, dict) or set(libraries) != expected):
        raise ValueError(f"Invalid graphics manifest for {rid}")
    files = {manifest: raw}
    for name in sorted(expected):
        if names.count(prefix + name) != 1:
            raise ValueError(f"Duplicate graphics library: {name}")
        payload = archive.read(prefix + name)
        if not payload or hashlib.sha256(payload).hexdigest() != libraries[name]:
            raise ValueError(f"Graphics checksum mismatch: {name}")
        files[name] = payload
    return files


def install(archive, rid, version, output, local=False):
    if rid not in RIDS:
        raise ValueError(f"Unsupported runtime identifier: {rid}")
    prefix = f"runtimes/{rid}/native/"
    manifest_name = "webscene-native-runtime.json"
    if archive.namelist().count(prefix + manifest_name) != 1:
        raise ValueError("Missing or duplicate native manifest")
    manifest = json.loads(archive.read(prefix + manifest_name))
    expected = {
        "schemaVersion": 2,
        "packageVersion": version,
        "runtimeIdentifier": rid,
        "abiVersion": 3,
        "configuration": "Release",
    }
    for key, value in expected.items():
        if manifest.get(key) != value:
            raise ValueError(f"Unexpected {key}: {manifest.get(key)!r}, expected {value!r}")
    assets = [
        ("fileName", "sha256", LIBRARIES[rid.split("-")[0]]),
        ("icuFileName", "icuSha256", "icudtl.dat"),
        ("snapshotFileName", "snapshotSha256", "webscene_bootstrap_snapshot.bin"),
        ("snapshotMetadataFileName", "snapshotMetadataSha256", "webscene_bootstrap_snapshot.meta"),
    ]
    files = graphics_assets(archive, prefix, rid)
    for file_key, hash_key, name in assets:
        if manifest.get(file_key) != name or archive.namelist().count(prefix + name) != 1:
            raise ValueError(f"Invalid runtime asset: {name}")
        data = archive.read(prefix + name)
        if hashlib.sha256(data).hexdigest() != manifest[hash_key].lower():
            raise ValueError(f"Checksum mismatch: {name}")
        files[name] = data
    # PR and release builds may have identical version strings. Never mix
    # their libraries, ICU data and startup snapshots in one directory.
    metadata = json.dumps(manifest, sort_keys=True).encode()
    if local:
        # A rebuilt sidecar need not change the main library's digest.
        identity = metadata + files.get("webscene-graphics-runtime.json", b"")
        destination = output / "build" / hashlib.sha256(identity).hexdigest() / rid
    else:
        destination = output / VERSION / rid
    destination.mkdir(parents=True, exist_ok=True)
    for name, data in files.items():
        (destination / name).write_bytes(data)
    (destination / manifest_name).write_bytes(metadata)
    return destination / manifest["fileName"]


def main():
    system = {"Darwin": "osx", "Linux": "linux", "Windows": "win"}.get(platform.system())
    arch = {"aarch64": "arm64", "arm64": "arm64", "amd64": "x64", "x86_64": "x64"}.get(platform.machine().lower())
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rid", default=f"{system}-{arch}", choices=sorted(RIDS))
    parser.add_argument("--output", type=Path, default=Path(__file__).resolve().parents[1] / "target" / "runtime")
    parser.add_argument("--package", type=Path, help="Local NuGet package from a trusted native build")
    parser.add_argument("--version", help="Expected package version, required with --package")
    args = parser.parse_args()
    if bool(args.package) != bool(args.version):
        parser.error("--package and --version must be supplied together")
    if args.rid not in RIDS:
        parser.error("Cannot determine the runtime identifier, specify --rid")
    source = args.package
    if not source:
        package = f"webscene.nativeengine.runtime.{args.rid}"
        url = f"https://api.nuget.org/v3-flatcontainer/{package}/{VERSION}/{package}.{VERSION}.nupkg"
        with urllib.request.urlopen(url, timeout=120) as response:
            source = io.BytesIO(response.read())
    with zipfile.ZipFile(source) as archive:
        print(install(archive, args.rid, args.version or VERSION, args.output.resolve(), bool(args.package)))


if __name__ == "__main__":
    main()
