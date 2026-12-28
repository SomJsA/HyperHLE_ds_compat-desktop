"""Assemble a desktop candidate from an already built runtime."""

import argparse
from dataclasses import dataclass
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


@dataclass(frozen=True)
class Channel:
    tag: str
    installer_stem: str
    display_name: str
    deb_version: str
    mac_version: str
    mac_build: str


LEGACY = Channel("r0.9-rc1", "r0.9", "R0.9", "0.9.0~rc1", "0.9.0", "0.9.0.1")
R7_BETA = Channel("R7-beta1", "R7-beta1", "R7 Beta", "0.9.1~r7.beta1", "0.9.1", "901")
R71 = Channel("R7.1", "R7.1", "R7.1", "0.9.2~r7.1", "0.9.2", "902")
R8_RC = Channel("R8-rc3", "R8-rc3", "R8 RC3", "0.9.3~r8.rc3", "0.9.3", "905")


R85 = Channel("R8.5", "R8.5", "R8.5", "0.9.5+r8.5", "0.9.5", "907")
R86 = Channel("R8.6-IAP", "R8.6-IAP", "R8.6 IAP", "0.9.6+r8.6", "0.9.6", "908")
R861 = Channel("R8.6.1", "R8.6.1", "R8.6.1", "0.9.7+r8.6.1", "0.9.7", "909")
R890Q = Channel("R8.9.0Q", "R8.9.0Q", "R8.9.0Q", "0.9.9+r8.9.0q", "0.9.9", "911")
R889 = Channel("R8.8.9", "R8.8.9", "R8.8.9", "0.9.8+r8.8.9", "0.9.8", "910")
R82_FLOAT = Channel("R8.2.float", "R8.2.float", "R8.2.float", "0.9.4+r8.2.float", "0.9.4", "906")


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


def project_name(channel):
    return "DeadSpaceMobile-Restored" if channel in (R8_RC, R82_FLOAT, R85, R86, R861, R889, R890Q) else "Dead Space Mobile"


def make_mac_app(stage, source, launcher, channel):
    app = stage / (project_name(channel) + ".app")
    contents = app / "Contents"
    resources = contents / "Resources"
    executable = contents / "MacOS" / "touchHLE"
    resources.mkdir(parents=True)
    executable.parent.mkdir()
    shutil.copy2(source, executable)
    executable.chmod(0o755)
    copy_data(resources)
    app_entry = executable
    if launcher:
        app_entry = executable.with_name("r09-launcher")
        shutil.copy2(launcher, app_entry)
        app_entry.chmod(0o755)
        for binary in (executable, app_entry):
            subprocess.run(["codesign", "--force", "--sign", "-", str(binary)], check=True)
    with (contents / "Info.plist").open("wb") as plist:
        plistlib.dump({
            "CFBundleIdentifier": "io.github.somjsa.DeadSpaceMobile",
            "CFBundleExecutable": app_entry.name,
            "CFBundleName": project_name(channel),
            "CFBundleDisplayName": project_name(channel),
            "CFBundlePackageType": "APPL",
            # Let macOS expose its per-application language selector. The
            # launcher reads AppleLanguages; the game supplies the text banks.
            "CFBundleDevelopmentRegion": "en",
            "CFBundleLocalizations": ["en", "zh-Hans", "zh-Hant", "fr", "de", "it", "ko", "es"],
            "CFBundleShortVersionString": channel.mac_version,
            "CFBundleVersion": channel.mac_build,
            "NSHighResolutionCapable": True,
        }, plist)
    subprocess.run(["codesign", "--force", "--sign", "-", str(app)], check=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", str(app)], check=True)
    return executable


def make_installer(stage, target, output, channel):
    brand = project_name(channel) if channel in (R82_FLOAT, R85, R86, R861, R889, R890Q) else PRODUCT
    name = f"{brand}-{channel.installer_stem}-{target}"
    root = stage.parent / "installer-root"
    if target.startswith("linux-"):
        arch = {"linux-x86_64": "amd64", "linux-arm64": "arm64"}[target]
        shutil.copytree(stage, root / "usr/lib/deadspace-mobile-r09")
        applications = root / "usr/share/applications"
        applications.mkdir(parents=True)
        (applications / "deadspace-mobile-r09.desktop").write_text(
            f"[Desktop Entry]\nType=Application\nName={project_name(channel)} {channel.display_name}\n"
            "Exec=/usr/lib/deadspace-mobile-r09/r09-launcher\nTerminal=false\nCategories=Game;\n",
            encoding="utf-8",
        )
        control = root / "DEBIAN"
        control.mkdir()
        (control / "control").write_text(
            f"Package: deadspace-mobile-r09\nVersion: {channel.deb_version}\nArchitecture: {arch}\n"
            "Section: games\nPriority: optional\nMaintainer: SomJs\n"
            "Depends: zenity, xdg-utils, libgl1\n"
            f"Description: {project_name(channel)} {channel.display_name} experimental desktop host\n",
            encoding="ascii",
        )
        installer = output / f"{name}.deb"
        subprocess.run(["dpkg-deb", "--root-owner-group", "--build", str(root), str(installer)], check=True)
    else:
        app = stage / (project_name(channel) + ".app")
        destination = root / "Applications" / app.name
        destination.parent.mkdir(parents=True)
        subprocess.run(["ditto", str(app), str(destination)], check=True)
        installer = output / f"{name}.pkg"
        subprocess.run([
            "pkgbuild", "--root", str(root), "--identifier", "io.github.somjsa.DeadSpaceMobile.r09",
            "--version", channel.mac_version, "--install-location", "/", str(installer),
        ], check=True)
    checksum = installer.with_suffix(installer.suffix + ".sha256")
    checksum.write_text(f"{sha256(installer)}  {installer.name}\n", encoding="ascii")
    return installer


def check_start(executable, cwd, implementation, channel):
    with tempfile.TemporaryDirectory(prefix="deadspace-r09-smoke-") as user_data:
        env = dict(os.environ, TOUCHHLE_USER_DATA_DIR=user_data)
        result = subprocess.run(
            [str(executable), "--help"], cwd=cwd, env=env, check=True,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, encoding="utf-8", errors="replace", timeout=60,
        )
    banner = result.stdout.split("\n", 1)[0]
    if channel in (R8_RC, R82_FLOAT, R85, R86, R861, R889, R890Q) and executable.name == "r09-launcher":
        label = channel.display_name if channel != R8_RC else "R8"
        banner = next((line for line in result.stdout.splitlines()
                       if line.startswith(f"{project_name(channel)} {label} ")), "")
    identifies_runtime = implementation[:7] in banner
    if channel == LEGACY:
        identifies_runtime = identifies_runtime or LEGACY.tag in result.stdout
    if "Usage:" not in result.stdout or not identifies_runtime:
        raise RuntimeError(f"The startup probe did not identify {implementation[:7]}:\n{result.stdout}")
    return banner


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=MACHINES)
    parser.add_argument("--runtime", required=True, type=Path)
    parser.add_argument("--launcher", type=Path)
    parser.add_argument("--desktop-launcher", type=Path, help="native R0.9 launcher for an installable Linux or macOS package")
    parser.add_argument("--windows-installer-payload", type=Path, help="stage the Windows ARM64 installer program files")
    parser.add_argument("--output", required=True, type=Path)
    channels = parser.add_mutually_exclusive_group()
    channels.add_argument("--r7-beta", action="store_true", help="version a native Linux or macOS R7 package")
    channels.add_argument("--r71", action="store_true", help="version a native Linux or macOS R7.1 package")
    channels.add_argument("--r8-rc", action="store_true", help="package the native R8 test candidate")
    channels.add_argument("--r85", action="store_true", help="package the R8.5 desktop candidate")
    channels.add_argument("--r86", action="store_true", help="package the R8.6 IAP desktop release")
    channels.add_argument("--r890q", action="store_true", help="package the local R8.9.0Q candidate")
    channels.add_argument("--r889", action="store_true", help="package the R8.8.9 desktop release")
    channels.add_argument("--r861", action="store_true", help="package the R8.6.1 desktop release")
    channels.add_argument("--r82-float", action="store_true", help="package the R8.2.float desktop release")
    parser.add_argument("--runtime-source", help="Git revision of the previously built R7 Beta or R8.6.1 runtime")
    parser.add_argument("--archive-only", action="store_true", help="omit the system installer")
    parser.add_argument("--cross-build", action="store_true", help="record header validation without executing a foreign target")
    parser.add_argument("--exit-diagnostic", action="store_true",
                        help="package only a native Linux x86_64 runtime for an isolated exit trace")
    args = parser.parse_args()
    if args.exit_diagnostic and (args.target != "linux-x86_64" or args.cross_build or args.launcher or args.desktop_launcher):
        parser.error("exit diagnostics require a native Linux x86_64 runtime")
    system, expected_machine = MACHINES[args.target]
    if machine(args.runtime, system) != expected_machine:
        parser.error("runtime architecture does not match the selected target")
    if system == "windows" and not args.launcher:
        parser.error("--launcher is required for Windows bundles")
    if system == "macos" and args.cross_build:
        parser.error("macOS packages require native app signing and launch validation")
    if args.desktop_launcher and (system == "windows" or args.cross_build or machine(args.desktop_launcher, system) != expected_machine):
        parser.error("native desktop launcher architecture does not match the package")
    if args.windows_installer_payload and (args.target != "windows-arm64" or args.windows_installer_payload.exists()):
        parser.error("Windows ARM64 installer payload requires a new staging path")
    if (args.r7_beta or args.r71 or args.r8_rc or args.r82_float or args.r85 or args.r86 or args.r861 or args.r889 or args.r890q) and (system == "windows" or args.cross_build or args.exit_diagnostic):
        parser.error("Desktop channels require a native Linux or macOS runtime")
    if (args.r8_rc or args.r82_float or args.r85 or args.r86 or args.r861 or args.r889 or args.r890q) and not args.desktop_launcher:
        parser.error("R8 requires the matching native desktop launcher")
    if args.runtime_source and not (args.r7_beta or args.r861):
        parser.error("--runtime-source requires --r7-beta or --r861")

    channel = R890Q if args.r890q else R889 if args.r889 else R861 if args.r861 else R86 if args.r86 else R85 if args.r85 else R82_FLOAT if args.r82_float else R8_RC if args.r8_rc else R71 if args.r71 else R7_BETA if args.r7_beta else LEGACY
    packaging_source = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    implementation = packaging_source
    if args.runtime_source:
        result = subprocess.run(["git", "rev-parse", "--verify", "--end-of-options",
                                 f"{args.runtime_source}^{{commit}}"], cwd=ROOT, text=True, capture_output=True)
        if result.returncode:
            parser.error("--runtime-source must name an available Git commit")
        implementation = result.stdout.strip()
        if subprocess.run(["git", "merge-base", "--is-ancestor", implementation, packaging_source], cwd=ROOT).returncode:
            parser.error("The runtime source must be an ancestor of the packaging source")
    submodules = subprocess.check_output(
        ["git", "ls-tree", implementation, "vendor/dynarmic", "vendor/libxml2", "vendor/openal-soft",
         "vendor/rust-sdl2", "vendor/stb"],
        cwd=ROOT, text=True,
    )
    pins = {path: oid.split()[-1] for oid, path in (line.split("\t", 1) for line in submodules.splitlines())}
    args.output.mkdir(parents=True, exist_ok=True)
    brand = project_name(channel) if args.r82_float or args.r85 or args.r86 or args.r861 or args.r889 or args.r890q else PRODUCT
    stem = f"{brand}-{channel.tag}-{args.target}"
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
            executable = make_mac_app(stage, args.runtime, args.desktop_launcher, channel)
        else:
            game = stage
            if args.windows_installer_payload:
                game = stage / "Game"
                game.mkdir()
            executable = game / ("touchHLE.exe" if system == "windows" else "touchHLE")
            shutil.copy2(args.runtime, executable)
            if not args.exit_diagnostic:
                copy_data(game)
            if system == "windows":
                shutil.copy2(args.launcher, stage / "DeadSpace Launcher.exe")
                if args.windows_installer_payload:
                    defaults = stage / "Defaults"
                    defaults.mkdir()
                    (defaults / "DeadSpace-Launcher.ini").write_text("save_mode=文档（当前用户）\n", encoding="utf-8")
                    (game / "manifest.json").write_text(json.dumps({"version": "r0.9-rc1"}) + "\n", encoding="utf-8")
                else:
                    (stage / "DeadSpace-Launcher.ini").write_text("save_mode=便携（启动器目录）\n", encoding="utf-8")
            else:
                executable.chmod(0o755)
                if not args.exit_diagnostic:
                    launcher = stage / ("Start " + project_name(channel) + ".sh")
                    shutil.copy2(ROOT / "tools/r09-desktop/run-linux.sh", launcher)
                    launcher.chmod(0o755)
                    if args.desktop_launcher:
                        launcher = stage / "r09-launcher"
                        shutil.copy2(args.desktop_launcher, launcher)
                        launcher.chmod(0o755)

        shutil.copy2(ROOT / "LICENSE", stage / "LICENSE")
        if not args.exit_diagnostic:
            guide = "R8.9.0Q.md" if args.r890q else "R8.8.9.md" if args.r889 else "R8.5.md" if args.r85 or args.r86 or args.r861 else "R8.2.float.md" if args.r82_float else "R8.md" if args.r8_rc else "README.md"
            shutil.copy2(ROOT / "tools/r09-desktop" / guide, stage / "README.md")
            if args.r861 or args.r889 or args.r890q:
                shutil.copy2(ROOT / "tools/r09-desktop/R8.6.1.md", stage / "INPUT-REPORT.md")
        start = None if args.cross_build else check_start(executable, executable.parent, implementation, channel)
        metadata = {
            "candidate": channel.tag,
            "target": args.target,
            "source_commit": implementation,
            "desktop_submodules": pins,
            "native_header": hex(expected_machine),
            "cli_start": start,
            "runtime": executable.relative_to(stage).as_posix(),
            "runtime_sha256": sha256(executable),
        }
        if args.r8_rc or args.r85:
            metadata["distribution"] = "private-test"
        elif args.r82_float or args.r86 or args.r861 or args.r889 or args.r890q:
            metadata["distribution"] = "release"
        if args.r7_beta or args.r71 or args.r8_rc or args.r82_float or args.r85 or args.r86 or args.r861 or args.r889 or args.r890q:
            metadata["packaging_source_commit"] = packaging_source
            metadata["package_version"] = channel.deb_version if system == "linux" else channel.mac_version
        if args.exit_diagnostic:
            metadata["purpose"] = "native-exit-trace"
            metadata["requires_existing_candidate_assets"] = True
        if args.desktop_launcher:
            launcher = executable.with_name("r09-launcher")
            if args.r8_rc or args.r82_float or args.r85 or args.r86 or args.r861 or args.r889 or args.r890q:
                metadata["launcher_start"] = check_start(launcher, launcher.parent, implementation, channel)
            else:
                subprocess.run([str(launcher), "--help"], check=True, timeout=30)
            metadata["launcher"] = launcher.relative_to(stage).as_posix()
            metadata["launcher_sha256"] = sha256(launcher)
        (stage / "candidate.json").write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
        if args.windows_installer_payload:
            files = sorted(path.relative_to(stage).as_posix() for path in stage.rglob("*") if path.is_file())
            (stage / "r09-program-files.txt").write_text("\n".join(files) + "\n", encoding="utf-8")
        if args.desktop_launcher and not args.archive_only:
            installer = make_installer(stage, args.target, args.output.resolve(), channel)
            print(installer)
        if args.windows_installer_payload:
            shutil.copytree(stage, args.windows_installer_payload)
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
