"""Platform-independent tests for verified frame transport packages."""
from pathlib import Path
import tempfile
import unittest
from zipfile import ZipFile

from frame_bundle import pack, unpack
from test_fetch_runtime import package, VERSION

REVISION = "a" * 40


class FrameBundleTest(unittest.TestCase):
    def test_roundtrip_reproducibility_and_integrity(self):
        for rid in ["linux-x64", "win-x64", "osx-arm64"]:
            with self.subTest(rid=rid), tempfile.TemporaryDirectory() as folder, package(rid) as runtime:
                root = Path(folder)
                stream = root / "stream"
                stream.write_bytes(b"frame helper")
                engine = root / "native.nupkg"
                engine.write_bytes(runtime.fp.getvalue())
                args = stream, engine, rid, VERSION, REVISION
                archive, first = pack(*args, root / "one")
                _, second = pack(*args, root / "two")
                self.assertEqual(first, second)
                with self.assertRaises(ValueError):
                    unpack(archive, "0" * 64, root / "bad")
                self.assertFalse((root / "bad").exists())
                unpack(archive, first["archiveSha256"], root / "installed")
                helper = "stream.exe" if rid == "win-x64" else "stream"
                self.assertEqual((root / "installed" / helper).read_bytes(), stream.read_bytes())
                with ZipFile(archive) as files:
                    self.assertIn("webscene_bootstrap_snapshot.meta", files.namelist())
                with self.assertRaises(FileExistsError):
                    unpack(archive, first["archiveSha256"], root / "installed")
                with self.assertRaises(ValueError):
                    pack(stream, engine, rid, "1.0.99", REVISION, root / "other")

    def test_development_is_explicit(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            stream = root / "stream"
            library = root / "libwebscene_native_engine.so"
            for path in [library, stream, root / "icudtl.dat"]:
                path.write_bytes(b"content")
            with self.assertRaises(ValueError):
                pack(stream, library, "linux-x64", VERSION, REVISION, root, True)
            archive, _ = pack(stream, library, "linux-x64", "0.1.0-dev.test", REVISION, root, True)
            with ZipFile(archive) as files:
                self.assertIn(b'"development":true', files.read("frame-runtime.json"))
                self.assertNotIn("webscene_bootstrap_snapshot.bin", files.namelist())


if __name__ == "__main__":
    unittest.main()
