"""Small synthetic NuGet packages exercise the loader without executing code."""
import hashlib
import io
import json
from pathlib import Path
import tempfile
import unittest
import zipfile

from fetch_runtime import install, LIBRARIES, RIDS, VERSION


def package(rid, *, library=b"library", overrides=None, extra=None):
    raw = io.BytesIO()
    prefix = f"runtimes/{rid}/native/"
    manifest = dict(schemaVersion=2, abiVersion=3, packageVersion=VERSION,
                    runtimeIdentifier=rid, configuration="Release")
    assets = [
        ("fileName", "sha256", LIBRARIES[rid.split("-")[0]], library),
        ("icuFileName", "icuSha256", "icudtl.dat", b"icu"),
        ("snapshotFileName", "snapshotSha256", "webscene_bootstrap_snapshot.bin", b"snapshot"),
        ("snapshotMetadataFileName", "snapshotMetadataSha256", "webscene_bootstrap_snapshot.meta", b"metadata"),
    ]
    with zipfile.ZipFile(raw, "w") as archive:
        for name_key, hash_key, name, data in assets:
            manifest[name_key] = name
            manifest[hash_key] = hashlib.sha256(data).hexdigest().upper()
            archive.writestr(prefix + name, data)
        manifest.update(overrides or {})
        archive.writestr(prefix + "webscene-native-runtime.json", json.dumps(manifest))
        for name, data in (extra or {}).items():
            archive.writestr(name, data)
    return zipfile.ZipFile(raw)


def graphics(rid, build=b"1"):
    names = {
        "win-x64": ["webgpu_dawn.dll", "libEGL.dll", "libGLESv2.dll", "d3dcompiler_47.dll"],
        "osx-arm64": ["libwebgpu_dawn.dylib"],
    }
    if rid not in names:
        return {}
    prefix = f"runtimes/{rid}/native/"
    payloads = {name: name.encode() + build for name in names[rid]}
    hashes = {name: hashlib.sha256(data).hexdigest() for name, data in payloads.items()}
    payloads["webscene-graphics-runtime.json"] = json.dumps(
        dict(schemaVersion=1, rid=rid, libraries=hashes)).encode()
    return {prefix + name: data for name, data in payloads.items()}


class RuntimeTest(unittest.TestCase):
    def test_graphics_rebuilds_do_not_share_a_cache(self):
        for rid in ["win-x64", "osx-arm64"]:
            with self.subTest(rid=rid), tempfile.TemporaryDirectory() as folder:
                roots = set()
                for build in [b"1", b"2"]:
                    extra = graphics(rid, build)
                    with package(rid, extra=extra) as archive:
                        root = install(archive, rid, VERSION, Path(folder), local=True).parent
                        roots.add(root)
                        for name, data in extra.items():
                            self.assertEqual((root / Path(name).name).read_bytes(), data)
                self.assertEqual(len(roots), 2)

    def test_corrupt_or_unexpected_graphics_fail_before_installation(self):
        rid = "win-x64"
        prefix = f"runtimes/{rid}/native/"
        manifest = prefix + "webscene-graphics-runtime.json"
        for problem in ["missing-manifest", "missing-dll", "digest", "wrong-rid", "extra"]:
            with self.subTest(problem=problem), tempfile.TemporaryDirectory() as folder:
                extra = graphics(rid)
                if problem == "missing-manifest":
                    extra.pop(manifest)
                elif problem == "missing-dll":
                    extra.pop(prefix + "libEGL.dll")
                elif problem == "digest":
                    extra[prefix + "libEGL.dll"] = b"changed"
                else:
                    info = json.loads(extra[manifest])
                    if problem == "wrong-rid":
                        info["rid"] = "osx-arm64"
                    else:
                        info["libraries"]["other.dll"] = "a" * 64
                    extra[manifest] = json.dumps(info).encode()
                with package(rid, extra=extra) as archive, self.assertRaises(ValueError):
                    install(archive, rid, VERSION, Path(folder), local=True)
                self.assertEqual(list(Path(folder).iterdir()), [])

    def test_builds_cannot_replace_the_same_version_or_release(self):
        with tempfile.TemporaryDirectory() as folder:
            for rid in RIDS:
                with self.subTest(rid=rid), package(rid) as first, package(rid, library=b"new") as second:
                    release = install(first, rid, VERSION, Path(folder))
                    old = install(first, rid, VERSION, Path(folder), local=True)
                    new = install(second, rid, VERSION, Path(folder), local=True)
                    self.assertEqual(len({release, old, new}), 3)
                    self.assertEqual(release.read_bytes(), b"library")
                    self.assertEqual(old.read_bytes(), b"library")
                    self.assertEqual(new.read_bytes(), b"new")

    def test_bad_package_does_not_write_any_assets(self):
        for key, value in {
            "runtimeIdentifier": "win-x64", "packageVersion": "2.0.0", "schemaVersion": 1,
            "configuration": "Debug", "abiVersion": 2, "fileName": "../other",
            "icuSha256": "", "sha256": "", "snapshotSha256": "", "snapshotMetadataSha256": "",
        }.items():
            with self.subTest(key=key), tempfile.TemporaryDirectory() as folder:
                with package("linux-x64", overrides={key: value}) as archive:
                    with self.assertRaises(ValueError):
                        install(archive, "linux-x64", VERSION, Path(folder), local=True)
                    self.assertEqual(list(Path(folder).iterdir()), [])


if __name__ == "__main__":
    unittest.main()
