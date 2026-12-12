"""Small synthetic NuGet packages exercise the loader without executing code."""
import hashlib
import io
import json
from pathlib import Path
import tempfile
import unittest
import zipfile

from fetch_runtime import install, LIBRARIES, RIDS, VERSION


def package(rid, *, library=b"library", overrides=None):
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
    return zipfile.ZipFile(raw)


class RuntimeTest(unittest.TestCase):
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
