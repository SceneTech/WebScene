"""Platform-independent tests for verified frame transport packages."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from zipfile import ZipFile

from frame_bundle import native_metadata, pack, unpack
from test_fetch_runtime import graphics, package, VERSION

REVISION = "a" * 40


def stream_fixture(rid, revision=REVISION):
    return b"binary" + f"WebScene.FrameStream/1/{rid}/{revision}\0".encode() + b"payload"


def metadata(rid):
    name = "WebScene.NativeEngine.Runtime." + rid
    spec = (f'<package xmlns="urn:nuspec"><metadata><id>{name}</id><version>{VERSION}</version>'
            f'<repository type="git" commit="{REVISION}"/></metadata></package>')
    files = {name + ".nuspec": spec, "LICENSE": b"Native license",
             "licenses/HTML-PARSER-THIRD-PARTY-NOTICES.md": b"Parser notices"}
    for lib in ("ICU", "V8", "IXWebSocket"):
        files[f"licenses/{lib}-LICENSE.txt"] = lib.encode()
    if rid in ("osx-arm64", "win-x64"):
        path = f"runtimes/{rid}/native/webscene-graphics-runtime.json"
        manifest = json.loads(graphics(rid)[path])
        manifest["licenses"] = {}
        for component in (["dawn", "angle"] if rid == "win-x64" else ["dawn"]):
            data = (component + " notice").encode()
            name = component + "/" + hashlib.sha256(data).hexdigest() + ".txt"
            files["licenses/graphics/" + name] = data
            manifest["licenses"][component + "/LICENSE"] = "licenses/" + name
        files[path] = json.dumps(manifest).encode()
    return files


class FrameBundleTest(unittest.TestCase):
    def test_roundtrip_reproducibility_and_integrity(self):
        for rid in ["linux-x64", "win-x64", "osx-arm64"]:
            extra = {**graphics(rid), **metadata(rid)}
            with self.subTest(rid=rid), tempfile.TemporaryDirectory() as folder, package(rid, extra=extra) as runtime:
                root = Path(folder)
                stream = root / "stream"
                stream.write_bytes(stream_fixture(rid))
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
                installed = root / "installed"
                self.assertEqual((installed / "native-LICENSE").read_bytes(), b"Native license")
                self.assertEqual((installed / "native-V8-LICENSE.txt").read_bytes(), b"V8")
                for name in graphics(rid):
                    self.assertEqual((installed / Path(name).name).read_bytes(), extra[name])
                if graphics(rid):
                    self.assertIn(b"dawn notice", (installed / "native-graphics-NOTICES.txt").read_bytes())
                with ZipFile(archive) as files:
                    self.assertIn("webscene_bootstrap_snapshot.meta", files.namelist())
                with self.assertRaises(FileExistsError):
                    unpack(archive, first["archiveSha256"], root / "installed")
                with self.assertRaises(ValueError):
                    pack(stream, engine, rid, "1.0.99", REVISION, root / "other")
                stream.write_bytes(stream_fixture(rid, "b" * 40))
                with self.assertRaisesRegex(ValueError, "Native package commit"):
                    pack(stream, engine, rid, VERSION, "b" * 40, root / "other")

    def test_release_requires_one_matching_stream_identity(self):
        rid = "linux-x64"
        with tempfile.TemporaryDirectory() as folder, package(rid, extra=metadata(rid)) as runtime:
            root = Path(folder)
            stream = root / "stream"
            engine = root / "native.nupkg"
            engine.write_bytes(runtime.fp.getvalue())
            for problem, binary in {
                "missing": b"old build",
                "wrong platform": stream_fixture("win-x64"),
                "wrong architecture": stream_fixture("linux-arm64"),
                "different revision": stream_fixture(rid, "b" * 40),
                "truncated": stream_fixture(rid).split(b"\0")[0],
                "conflicting": stream_fixture(rid) + stream_fixture("win-x64"),
                "repeated": stream_fixture(rid) * 2,
            }.items():
                with self.subTest(problem=problem):
                    stream.write_bytes(binary)
                    with self.assertRaisesRegex(ValueError, "stream identity"):
                        pack(stream, engine, rid, VERSION, REVISION, root / "out")
                    self.assertFalse((root / "out").exists())

    def test_graphics_notices_are_complete_and_unmodified(self):
        rid = "win-x64"
        for problem in ("missing", "corrupted", "missing-map"):
            extra = {**graphics(rid), **metadata(rid)}
            notice = next(name for name in extra if name.startswith("licenses/graphics/angle/"))
            if problem == "missing":
                del extra[notice]
            elif problem == "corrupted":
                extra[notice] = b"altered"
            else:
                extra.update(graphics(rid))
            with self.subTest(problem=problem), package(rid, extra=extra) as runtime, self.assertRaises(ValueError):
                native_metadata(runtime, rid, VERSION, REVISION)

    def test_require_package_identity_and_notices(self):
        rid = "linux-x64"
        for problem in ("identity", "license", "path", "duplicate"):
            extra = metadata(rid)
            if problem == "identity":
                extra.pop("WebScene.NativeEngine.Runtime.linux-x64.nuspec")
            elif problem == "license":
                extra.pop("licenses/ICU-LICENSE.txt")
            elif problem == "duplicate":
                extra["licenses/v8-license.txt"] = b"ambiguous"
            else:
                extra["licenses/../unsafe.txt"] = b"unsafe"
            with self.subTest(problem=problem), tempfile.TemporaryDirectory() as folder, package(rid, extra=extra) as runtime:
                root = Path(folder)
                stream = root / "stream"
                stream.write_bytes(stream_fixture(rid))
                engine = root / "native.nupkg"
                engine.write_bytes(runtime.fp.getvalue())
                with self.assertRaises(ValueError):
                    pack(stream, engine, rid, VERSION, REVISION, root / "out")
                self.assertFalse((root / "out").exists())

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
