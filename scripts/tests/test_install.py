import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


INSTALLER = Path(__file__).resolve().parents[1] / "install.sh"
PACKAGE = "steamoxide-bin-1.0rc1-1-x86_64.pkg.tar.zst"
APPIMAGE = "SteamOxide-1.0-rc1-x86_64.AppImage"
PAYLOAD = "SteamOxide test package"
DIGEST = hashlib.sha256(PAYLOAD.encode()).hexdigest()


class InstallTest(unittest.TestCase):
    def run_installer(self, package=PACKAGE, checksum=DIGEST, manifest=True, appimage=False):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            bin_path = root / "bin"
            bin_path.mkdir()
            for tool in ("uname", "jq", "awk", "sha256sum", "mktemp", "rm", "mkdir", "install", "mv"):
                (bin_path / tool).symlink_to(shutil.which(tool))
            stubs = {
                "pacman": "exit 1",
                "sudo": '[[ $1 == pacman && $2 == -U && $# == 3 && -f $3 ]] && printf "%s" "$3" > "$MARKER"',
                "curl": '''
case "${!#}" in
    https://api.github.com/repos/oxidized-labs/SteamOxide/releases/latest)
        printf '%s' "$METADATA" ;;
    https://api.github.com/repos/oxidized-labs/SteamOxide/releases/tags/v1.0-rc1)
        printf '%s' "$METADATA" ;;
    https://github.com/oxidized-labs/SteamOxide/releases/download/v1.0-rc1/SHA256SUMS-linux.txt)
        printf '%s  %s\\n' "$CHECKSUM" "$PACKAGE" ;;
    "https://github.com/oxidized-labs/SteamOxide/releases/download/v1.0-rc1/$PACKAGE")
        printf '%s' "$PAYLOAD" > "${@: -2:1}" ;;
    *) exit 44 ;;
esac
''',
            }
            for name, script in stubs.items():
                path = bin_path / name
                path.write_text("#!/bin/bash\n" + script + "\n")
                path.chmod(0o755)
            assets = [{"name": package, "digest": f"sha256:{DIGEST}"}]
            if manifest:
                assets.append({"name": "SHA256SUMS-linux.txt"})
            marker = root / "package-manager-called"
            env = {
                "PATH": str(bin_path), "TMPDIR": work, "HOME": work,
                "MARKER": str(marker), "PAYLOAD": PAYLOAD, "CHECKSUM": checksum,
                "PACKAGE": package,
                "METADATA": json.dumps({"tag_name": "v1.0-rc1", "assets": assets}),
            }
            if appimage:
                env.update(STEAMOXIDE_FORMAT="appimage", STEAMOXIDE_VERSION="1.0-rc1")
            result = subprocess.run(
                ["/bin/bash"], input=INSTALLER.read_text(), text=True,
                capture_output=True, env=env, check=False,
            )
            target = root / ".local/bin/steamoxide-appimage"
            if appimage:
                self.assertEqual(target.read_text(), PAYLOAD)
                self.assertTrue(os.access(target, os.X_OK))
            if marker.exists():
                self.assertFalse(Path(marker.read_text()).exists())
            return result, marker.exists()

    def test_arch_install_from_release_manifest(self):
        result, called = self.run_installer()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(called)

    def test_arch_install_from_older_release(self):
        result, called = self.run_installer(manifest=False)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(called)

    def test_bad_manifest_stops_before_package_manager(self):
        for checksum in ("", "0" * 64):
            with self.subTest(checksum=checksum):
                result, called = self.run_installer(checksum=checksum)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("SHA-256", result.stderr)
                self.assertFalse(called)

    def test_appimage_uses_pinned_version_without_sudo(self):
        result, called = self.run_installer(package=APPIMAGE, appimage=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(called)


if __name__ == "__main__":
    unittest.main()
