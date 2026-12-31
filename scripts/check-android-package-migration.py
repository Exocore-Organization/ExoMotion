#!/usr/bin/env python3
"""Offline checks for the Android v1.1.9 install identity boundary."""
import importlib.util
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET

from android_identity import package_for_tag, compatible_apk_tags

ROOT = pathlib.Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "scripts"
ANDROID = "{http://schemas.android.com/apk/res/android}"

def load(name, filename):
    spec = importlib.util.spec_from_file_location(name, SCRIPTS / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module

class MigrationTests(unittest.TestCase):
    def test_install_identity_and_implementation_namespace(self):
        manifest = ET.parse(ROOT / "packaging/android/AndroidManifest.xml").getroot()
        tag = "v" + manifest.get(ANDROID + "versionName")
        self.assertEqual(manifest.get("package"), package_for_tag(tag))
        app = manifest.find("application")
        self.assertEqual(app.find("activity").get(ANDROID + "name"), "com.exomotion.EditorActivity")
        self.assertEqual(app.find("service").get(ANDROID + "name"), "com.exomotion.EditorActivity$McpService")
        self.assertEqual(app.find("receiver").get(ANDROID + "name"), "com.exomotion.UpdateReceiver")
        self.assertEqual(app.get(ANDROID + "allowBackup"), "false")
        self.assertEqual(app.find("receiver").get(ANDROID + "exported"), "false")
        self.assertTrue((ROOT / "packaging/android/EditorActivity.java").read_text().startswith("package com.exomotion;"))
        self.assertIn("Java_com_exomotion_EditorActivity_bind", (ROOT / "app/src/android.rs").read_text())
        for script in ("package-apk.sh", "sign-apk-matrix.sh", "release.sh", "android-verification.sh", "android-editor-profile.sh", "local-thumbnails.sh"):
            self.assertIn("org.exocore.exomotion", (SCRIPTS / script).read_text(), script)
        self.assertIn('activity=com.exomotion.EditorActivity', (SCRIPTS / "package-apk.sh").read_text())
        self.assertIn('DEFAULT_PACKAGE: &str = "org.exocore.exomotion"', (ROOT / "tools/src/sdk.rs").read_text())

    def test_boundary(self):
        self.assertEqual(package_for_tag("v1.1.8"), "com.exomotion")
        self.assertEqual(package_for_tag("v1.1.8", "debug"), "com.exomotion.debug")
        self.assertEqual(package_for_tag("v1.1.9"), "org.exocore.exomotion")
        self.assertEqual(package_for_tag("v1.1.9", "debug"), "org.exocore.exomotion.debug")
        self.assertFalse(compatible_apk_tags("v1.1.8", "v1.1.9"))
        self.assertTrue(compatible_apk_tags("v1.1.9", "v1.2.0"))
        with self.assertRaises(ValueError):
            package_for_tag("unknown")

    def test_generator_and_publisher_reject_cross_identity(self):
        with tempfile.TemporaryDirectory() as t:
            directory = pathlib.Path(t)
            result = subprocess.run([sys.executable, str(SCRIPTS / "generate-apk-deltas.py"),
                "--from-tag", "v1.1.8", "--to-tag", "v1.1.9",
                "--old-dir", t, "--new-dir", t, "--output-dir", t], capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("no cross-package delta", result.stderr)
            self.assertEqual(list(directory.iterdir()), [])
            (directory / "APK-DELTAS-v1.1.8-to-v1.1.9-release.json").write_text(
                json.dumps({"format": "EXODLT01", "deltas": []}))
            with self.assertRaisesRegex(ValueError, "Cross-package"):
                load("verifier", "check-apk-deltas.py").check("v1.1.9", directory)

    def test_multi_base_plan_skips_android_but_preserves_desktop(self):
        module = load("multi", "multi-release-deltas.py")
        import types
        with tempfile.TemporaryDirectory() as t:
            root = pathlib.Path(t)
            target = root / "new"
            target.mkdir()
            names = [module.artifact_name(kind, "v1.1.9") for kind in ("apk-64bit", "windows-x64")]
            for name in names:
                (target / name).write_bytes(b"fixture")
            def asset(name):
                return {"name": name, "size": 7, "digest": "sha256:" + "0"*64, "state": "uploaded",
                        "browser_download_url": f"{module.DOWNLOAD}/v1.1.8/{name}"}
            jobs, budget, _ = module.plan(types.SimpleNamespace(kind=["apk-64bit", "windows-x64"], base_dir=[],
                new_dir=target, target="v1.1.9", cache_dir=root / "cache"),
                [("v1.1.8", {"assets": [asset(n) for n in names]})])
            self.assertEqual([job[1] for job in jobs], ["windows-x64"])
            self.assertEqual(budget, 7)
            self.assertFalse((root / "cache").exists())

if __name__ == "__main__":
    unittest.main()
