"""Run the repository's CPU skinning tests without starting a game or device."""
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile


def main():
    if platform.machine().lower() not in {"aarch64", "arm64", "x86_64", "amd64"}:
        raise SystemExit("The checked kernel requires ARM64 or x86-64")
    compiler = os.environ.get("CXX") or shutil.which("clang++") or "c++"
    src = Path(__file__).resolve().parents[2] / "src"
    with tempfile.TemporaryDirectory(prefix="skin-vectors-") as folder:
        work = Path(folder)
        obj = work / "kernel.o"
        binary = work / ("tests.exe" if os.name == "nt" else "tests")
        subprocess.run(
            [compiler, "-std=c++17", "-O2", "-ffp-contract=off", "-fno-fast-math",
             "-frounding-math", "-c", str(src / "ds_skin_vectors.cpp"), "-o", str(obj)],
            check=True,
        )
        names = ("ds_skin_vectors", "ds_skin_math_policy", "ds_skin_math_bounds")
        for name in names:
            shutil.copyfile(src / f"{name}.rs", work / f"{name}.rs")
        main_rs = work / "check.rs"
        main_rs.write_text("".join(f"mod {name};\n" for name in names), encoding="utf-8")
        subprocess.run(
            ["rustc", "--edition", "2021", "--test", "-C", "opt-level=2",
             "-C", f"link-arg={obj}", str(main_rs), "-o", str(binary)], check=True,
        )
        subprocess.run([str(binary), "--test-threads=1"], check=True)


if __name__ == "__main__":
    main()
