"""Tests for homebrew_cask.py: python3 -m unittest discover .github/scripts"""

import contextlib
import io
import sys
import unittest
from unittest import mock

import homebrew_cask as cask

VERSION = "0.7.0"
URL = (
    "https://github.com/kerwincarpede/gimbal/releases/download/"
    "v0.7.0/Gimbal_0.7.0_aarch64.dmg"
)
SHA256 = "ab" * 32


class Render(unittest.TestCase):
    def setUp(self):
        self.rb = cask.render(VERSION, URL, SHA256)

    def test_names_the_release_and_its_dmg(self):
        self.assertTrue(self.rb.startswith('cask "gimbal" do\n'))
        self.assertIn('  version "0.7.0"\n', self.rb)
        self.assertIn(f'  sha256 "{SHA256}"\n', self.rb)
        self.assertIn(f'  url "{URL}"\n', self.rb)
        self.assertIn('  app "Gimbal.app"\n', self.rb)
        self.assertTrue(self.rb.endswith("\nend\n"))

    def test_needs_apple_silicon(self):
        self.assertIn("  depends_on arch: :arm64\n", self.rb)

    def test_leaves_updates_to_the_app(self):
        self.assertIn("  auto_updates true\n", self.rb)

    def test_clears_quarantine_after_installing(self):
        self.assertIn("  postflight do\n", self.rb)
        self.assertIn('system_command "/usr/bin/xattr"', self.rb)
        self.assertIn(
            'args: ["-dr", "com.apple.quarantine", "#{appdir}/Gimbal.app"]', self.rb
        )

    def test_zaps_the_app_data(self):
        for path in [
            "~/Library/Application Support/com.kerwincarpede.gimbal",
            "~/Library/Caches/com.kerwincarpede.gimbal",
            "~/Library/Preferences/com.kerwincarpede.gimbal.plist",
            "~/Library/WebKit/com.kerwincarpede.gimbal",
        ]:
            with self.subTest(path=path):
                self.assertIn(f'"{path}",', self.rb)

    def test_zaps_the_login_item(self):
        self.assertIn('"~/Library/LaunchAgents/Gimbal.plist",', self.rb)

    def test_blocks_are_balanced(self):
        lines = self.rb.splitlines()
        opened = sum(line.rstrip().endswith((" do", "[")) for line in lines)
        closed = sum(line.strip() in ("end", "]") for line in lines)
        self.assertEqual(opened, closed)

    def test_accepts_a_tag_and_an_uppercase_hash(self):
        self.assertEqual(cask.render("v0.7.0", URL, SHA256.upper()), self.rb)


class Rejects(unittest.TestCase):
    def test_a_bad_version(self):
        for version in ["", "latest", "0.7", '0.7.0"']:
            with self.subTest(version=version), self.assertRaises(ValueError):
                cask.render(version, URL, SHA256)

    def test_a_bad_url(self):
        for url in [
            "http://example.com/Gimbal_0.7.0_aarch64.dmg",
            "https://example.com/Gimbal_0.7.0_aarch64.zip",
            "https://example.com/Gimbal_0.7.0_universal.dmg",
            "https://example.com/Gimbal_0.7.0_x64.dmg",
            'https://example.com/"#{x}"_aarch64.dmg',
        ]:
            with self.subTest(url=url), self.assertRaises(ValueError):
                cask.render(VERSION, url, SHA256)

    def test_a_bad_hash(self):
        for sha256 in ["", "ab" * 31, "zz" * 32]:
            with self.subTest(sha256=sha256), self.assertRaises(ValueError):
                cask.render(VERSION, URL, sha256)


class Main(unittest.TestCase):
    def run_main(self, *args):
        argv = ["homebrew_cask.py", *args]
        out = io.StringIO()
        with mock.patch.object(sys, "argv", argv), contextlib.redirect_stdout(out):
            cask.main()
        return out.getvalue()

    def test_prints_the_cask(self):
        printed = self.run_main("--version", VERSION, "--url", URL, "--sha256", SHA256)
        self.assertEqual(printed, cask.render(VERSION, URL, SHA256))

    def test_exits_with_the_error(self):
        with self.assertRaises(SystemExit) as raised:
            self.run_main("--version", "latest", "--url", URL, "--sha256", SHA256)
        self.assertEqual(str(raised.exception.code), "not a version: 'latest'")


if __name__ == "__main__":
    unittest.main()
