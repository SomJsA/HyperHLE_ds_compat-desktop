"""Assemble a private R0.9 desktop candidate from an already built runtime."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import shutil
import struct
import subprocess
import tarfile
import tempfile
import zipfile


ROOT = Path(__file__).resolve().parents[2]
TAG = "r0.9-rc1"
PRODUCT = "DeadSpaceMobile"
RESOURCES = ("touchHLE_dylibs", "touchHLE_fonts", "touchHLE_default_options.txt")
MACHINES = {
    "windows-x86_64": ("windows", 0x8664),
    "windows-arm64": ("windows", 0xAA64),
    "linux-x86_64": ("linux", 62),
    "linux-arm64": ("linux", 183),
    "macos-x86_64": ("macos", 0x01000007),
    "macos-arm64": ("macos", 0x0100000C),
}


def machine(path, system):
    with path.open("rb") as binary:
        header = binary.read(64)
        if system == "windows" and header.startswith(b"MZ") and len(header) == 64:
            binary.seek(struct.unpack_from("<I", header, 60)[0])
            pe = binary.read(6)
            if len(pe) == 6 and pe.startswith(b"PE\0\0"):
                return struct.unpack_from("<H", pe, 4)[0]
        elif system == "linux" and header.startswith(b"\x7fELF\x02\x01") and len(header) == 64:
            return struct.unpack_from("<H", header, 18)[0]
        elif system == "macos" and header.startswith(b"\xcf\xfa\xed\xfe") and len(header) == 64:
            return struct.unpack_from("<I", header, 4)[0]
    raise ValueError(f"Invalid {system} executable header in {path}")


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def copy_data(directory):
    for name in RESOURCES:
        source = ROOT / name
        destination = directory / name
        if source.is_dir():
            shutil.copytree(source, destination)
        else:
            shutil.copy2(source, destination)


def make_mac_app(stage, source):
    app = stage / "Dead Space Mobile.app"
    contents = app / "Contents"
    resources = contents / "Resources"
    executable = contents / "MacOS" / "touchHLE"
    resources.mkdir(parents=True)
    executable.parent.mkdir()
    shutil.copy2(source, executable)
    executable.chmod(0o755)
    copy_data(resources)
    with (contents / "Info.plist").open("wb") as plist:
        plistlib.dump({
            "CFBundleIdentifier": "io.github.somjsa.DeadSpaceMobile",
            "CFBundleExecutable": executable.name,
            "CFBundleName": "Dead Space Mobile",
            "CFBundleDisplayName": "Dead Space Mobile",
            "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": "0.9.0",
            "CFBundleVersion": "0.9.0.1",
            "NSHighResolutionCapable": True,
        }, plist)
    subprocess.run(["codesign", "--force", "--sign", "-", str(app)], check=True)
    subprocess.run(["codesign", "--verify", "--strict", str(app)], check=True)
    return executable


def check_start(executable, cwd, implementation):
    with tempfile.TemporaryDirectory(prefix="deadspace-r09-smoke-") as user_data:
        env = dict(os.environ, TOUCHHLE_USER_DATA_DIR=user_data)
        result = subprocess.run(
            [str(executable), "--help"], cwd=cwd, env=env, check=True,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8", errors="replace", timeout=60,
        )
    if "Usage:" not in result.stdout or not (
        implementation[:7] in result.stdout or TAG in result.stdout
    ):
        raise RuntimeError(f"The startup probe did not identify {implementation[:7]}:\n{result.stdout}")
    return result.stdout.splitlines()[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=MACHINES)
    parser.add_argument("--runtime", required=True, type=Path)
    parser.add_argument("--launcher", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--cross-build", action="store_true", help="record header validation without executing a foreign target")
    parser.add_argument("--exit-diagnostic", action="store_true",
                        help="package only a native Linux x86_64 runtime for an isolated exit trace")
    args = parser.parse_args()
    if args.exit_diagnostic and (args.target != "linux-x86_64" or args.cross_build or args.launcher):
        parser.error("exit diagnostics require a native Linux x86_64 runtime")
    system, expected_machine = MACHINES[args.target]
    if machine(args.runtime, system) != expected_machine:
        parser.error("runtime architecture does not match the selected target")
    if system == "windows" and not args.launcher:
        parser.error("--launcher is required for Windows bundles")
    if system == "macos" and args.cross_build:
        parser.error("macOS packages require native app signing and launch validation")

    implementation = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    submodules = subprocess.check_output(
        ["git", "ls-tree", "HEAD", "vendor/dynarmic", "vendor/libxml2", "vendor/openal-soft", "vendor/stb"],
        cwd=ROOT, text=True,
    )
    pins = {path: oid.split()[-1] for oid, path in (line.split("\t", 1) for line in submodules.splitlines())}
    args.output.mkdir(parents=True, exist_ok=True)
    stem = f"{PRODUCT}-{TAG}-{args.target}"
    if args.exit_diagnostic:
        stem = f"{PRODUCT}-r0.9-linux-x86_64-exit-diagnostic"
    suffix = ".tar.gz" if system == "linux" else ".zip"
    archive = args.output.resolve() / (stem + suffix)
    checksum = archive.with_suffix(archive.suffix + ".sha256")
    if archive.exists() or checksum.exists():
        parser.error("candidate output already exists")

    with tempfile.TemporaryDirectory(prefix="r09-package-", dir=args.output) as work:
        stage = Path(work).resolve() / stem
        stage.mkdir()
        if system == "macos":
            executable = make_mac_app(stage, args.runtime)
        else:
            executable = stage / ("touchHLE.exe" if system == "windows" else "touchHLE")
            shutil.copy2(args.runtime, executable)
            if not args.exit_diagnostic:
                copy_data(stage)
            if system == "windows":
                shutil.copy2(args.launcher, stage / "DeadSpace Launcher.exe")
                # A flat candidate package keeps settings and test progress under its own root.
                (stage / "DeadSpace-Launcher.ini").write_text("save_mode=便携（启动器目录）\n", encoding="utf-8")
            else:
                executable.chmod(0o755)
                if not args.exit_diagnostic:
                    launcher = stage / "Start Dead Space Mobile.sh"
                    shutil.copy2(ROOT / "tools/r09-desktop/run-linux.sh", launcher)
                    launcher.chmod(0o755)

        shutil.copy2(ROOT / "LICENSE", stage / "LICENSE")
        if not args.exit_diagnostic:
            shutil.copy2(ROOT / "tools/r09-desktop/README.md", stage / "README.md")
        start = None if args.cross_build else check_start(executable, stage, implementation)
        metadata = {
            "candidate": TAG,
            "target": args.target,
            "source_commit": implementation,
            "desktop_submodules": pins,
            "native_header": hex(expected_machine),
            "cli_start": start,
            "runtime": executable.relative_to(stage).as_posix(),
            "runtime_sha256": sha256(executable),
        }
        if args.exit_diagnostic:
            metadata["purpose"] = "native-exit-trace"
            metadata["requires_existing_candidate_assets"] = True
        (stage / "candidate.json").write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
        if system == "linux":
            with tarfile.open(archive, "x:gz") as package:
                package.add(stage, arcname=stem)
        elif system == "macos":
            subprocess.run(["ditto", "-c", "-k", "--keepParent", str(stage), str(archive)], check=True)
        else:
            with zipfile.ZipFile(archive, "x", compression=zipfile.ZIP_DEFLATED) as package:
                for path in sorted(stage.rglob("*")):
                    if path.is_file():
                        package.write(path, path.relative_to(stage.parent))
    checksum.write_text(f"{sha256(archive)}  {archive.name}\n", encoding="ascii")
    print(json.dumps(metadata))
    print(archive)


if __name__ == "__main__":
    main()
