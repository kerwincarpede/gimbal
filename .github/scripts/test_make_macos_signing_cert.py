"""Tests for make_macos_signing_cert.sh: python3 -m unittest discover .github/scripts"""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("make_macos_signing_cert.sh").resolve()


@unittest.skipUnless(shutil.which("openssl") and shutil.which("bash"), "needs openssl and bash")
class SigningCert(unittest.TestCase):
    def run_script(self, out):
        return subprocess.run(
            ["bash", str(SCRIPT), str(out)], capture_output=True, text=True
        )

    def test_writes_a_code_signing_p12_the_password_opens(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder, "signing")
            result = self.run_script(out)
            self.assertEqual(result.returncode, 0, result.stderr)
            p12 = out / "gimbal-signing.p12"
            password = (out / "gimbal-signing.password").read_text().strip()
            self.assertFalse((out / "key.pem").exists())
            # Whichever openssl wrote it, the same openssl must read it back.
            help_text = subprocess.run(
                ["openssl", "pkcs12", "-help"], capture_output=True, text=True
            )
            legacy = ["-legacy"] if "-legacy" in help_text.stdout + help_text.stderr else []
            cert = subprocess.run(
                ["openssl", "pkcs12", *legacy, "-in", str(p12), "-nokeys",
                 "-passin", f"pass:{password}"],
                capture_output=True, text=True,
            )
            self.assertEqual(cert.returncode, 0, cert.stderr)
            self.assertIn("Gimbal Self-Signed Code Signing", cert.stdout)

    def test_refuses_to_replace_an_existing_certificate(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            (out / "gimbal-signing.p12").write_text("keep me")
            result = self.run_script(out)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("refusing to replace", result.stderr)
            self.assertEqual((out / "gimbal-signing.p12").read_text(), "keep me")


if __name__ == "__main__":
    unittest.main()
