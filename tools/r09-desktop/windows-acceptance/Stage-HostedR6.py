"""Stage the complete R6 Lean installer input on a temporary native Windows runner."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
from uuid import UUID
import zipfile

NATIVE = "f4f4c42b90a5c3697189c1aecff392d8cf3e2444"
LAUNCHER = "51abfb55339fdc1561463b6dc92a1e8df48bb838"
TREE = "f4a8a4d53d06f3a32d01656e29ba143c9ef89ed5"
MAP_SHA = "d7e34034e8f19e29b552319145959999387a19d949b06a5272bc2a7fa28f47dc"
STAGE_LABEL = "R6-WinX86-Hosted-f4f4c42b"
PUBLIC_ASSETS = {
    "Assets/launcher/DeadSpace-Poster.png": "b204e995f16c2743ddb44dd49b86e3676999cea4b0540b678e2ebf2ce6468e7f",
    "Assets/launcher/input-prompts/License-Kenney.txt": "b99a8006957f596f604628d6f2c782a5533a07e557786f0729373660ef17ec2a",
    "Assets/launcher/input-prompts/preview.png": "b1cf9aa3720f458e5dd071c4d730197264978fa0dc18eb6f84b68206c6a68364",
    "Assets/launcher/input-prompts/README.md": "7650e8bb3b30b60bfeb5a8f0258f7180385e0da8d7f16161d9980afd7b756792",
    "Assets/launcher/input-prompts/tutorial-atlas.png": "77fbb84477b15712687ba6e5bc9daee2914b3f40038e755971c225f673b2a741",
    "Assets/launcher/input-prompts/tutorial-preview.jpg": "148f9517c76be040b2e65cbf4a1512bdfec67362cb74d860e6e2042488f9b15a",
    "Defaults/DeadSpace-Gamepad.ini": "50b7b58e8134d6dbf61e07730564495ec5ad3af8f35b1d22b0d13ee5f2c3a998",
    "Defaults/DeadSpace-Keys.ini": "c0ffdb94bb366e9105c2c6421c9e10283656c310ccf29dbfa811dc520c08b68b",
    "Defaults/DeadSpace-VisualCompat.ini": "57d6221a6e0df554b3cf4492b9f11a580c6048e9fcd89d08ba7f44fe63f66df2",
    "Defaults/overlay-style.json": "acb740b70d793a9f935aa81aaee6ef803a0d6d94d9e172898cc731fb3d39b2c0",
    "diagnostics/play-sessions/README.txt": "6a6ec9ba8a8014d024ef19b5d35a5811133f97de68e5abb46289f11f6f970144",
    "Docs/DIAGNOSTICS-README.txt": "8d7cb85a2c330cc4cccffa73ceec8a649291461e50ca4ca8c5d54384e93dcf17",
    "Docs/LICENSE": "9303ea1cfbf049945652668089d753fb1a7e1f2e52c680615c3d2cea7515c118",
    "Docs/NOTICE": "698f4bde45595c123c82f896f47bdcb2ef94f629e45b658b5543a6dc043a7aca",
    "Docs/OPTIONS_HELP.txt": "1cefd01a2cfd1f8cb9aad641548a5324fa5946ab1b77148b5fa334b7a941b6fa",
    "Game/res/overlay/ChapterChinese.ttf": "0c1d28b446f8a2d3089ce0c04d5c3f5140dcf40340ae9f06d11f18fec16d12db",
    "Game/res/overlay/ChapterEnglish.ttf": "2e0ff7df406910d3e8d2d9a74b129a818e9ee67f2b27434be1a0ed1b8fc15ad0",
    "Game/res/overlay/FONT-SOURCE-RussellSquare.txt": "2d3011d9259fe60c9befcfd9bb17701e84070a0a902cd5f362c664af50491410",
    "Game/res/overlay/LICENSE-Swei.txt": "7793f3e8aed95f51313e626120fac8c8558e3e5f909217a45c2e1217634a740f",
    "Game/touchHLE_default_options.txt": "833fc10ec90dd61973d54325727117be3f28c9b1d9b97e874ffa8d00274da1b6",
    "Game/touchHLE_dylibs/COPYING.libgcc": "e55f40e907647a4ae74b6f9cf10dd72ac9996c5d2b227d8e226e7154a85b531d",
    "Game/touchHLE_dylibs/COPYING.libsqlite3": "1daa71bcf364db429cb9d4207798bb4e314be9339b9d0679f8e8babaa585ccdd",
    "Game/touchHLE_dylibs/COPYING.libstdcxx": "e55f40e907647a4ae74b6f9cf10dd72ac9996c5d2b227d8e226e7154a85b531d",
    "Game/touchHLE_dylibs/COPYING.libz": "cd92782585d983f9086c3a6323a55ddf1db8a53a9e7bf5441f65501ea5dec51c",
    "Game/touchHLE_dylibs/libbz2.1.0.dylib": "d9f572f2bec9d0365345463374c10cdcd4ff392f4a3e8552ac3ca24182760ca3",
    "Game/touchHLE_dylibs/libc++.1.dylib": "c8b0ca8095ddc6607d4aef27b68d5400e8cfd0f6661f7ec974ebe3606b524c41",
    "Game/touchHLE_dylibs/libc++abi.dylib": "5c4d051286ed2366888365d2e54b9f8ced84988e3f407da7c9a38fd0f86aec65",
    "Game/touchHLE_dylibs/libgcc_s.1.dylib": "d758fbf1ac952532955d62866bd02df55315c0599f64bdd978ff941fccbdcf83",
    "Game/touchHLE_dylibs/libiconv.2.dylib": "711d568a80d129a44df07fa668f48aa2eb9e520e3deffc34b26023e9a10a93f7",
    "Game/touchHLE_dylibs/libsqlite3.dylib": "d3795f741db6ade461fa07edf13962858fcebc75c738c4c32634c390c93131b6",
    "Game/touchHLE_dylibs/libstdc++.6.0.9.dylib": "22bb45b80a1e590ca6f2e0bd07581084ac56b347b0c6005b05ca5551ef27142a",
    "Game/touchHLE_dylibs/libxml2.2.dylib": "51a7c6dda724587ff27a6770093217d4bd3d92762938a13e0e22c0ffcb2f83f8",
    "Game/touchHLE_dylibs/libz.1.2.3.dylib": "046a6ebfce00c9156091cac09ed5abfb43d6f9713b3fcb7855febe3461b01067",
    "Game/touchHLE_dylibs/README.md": "812d306b69d08ced7120c6790c994b7d5c81a62adb28db7cd4b2a1f4c3b8a847",
    "Game/touchHLE_fonts/Arial.ttf": "35c0f3559d8db569e36c31095b8a60d441643d95f59139de40e23fada819b833",
    "Game/touchHLE_fonts/helvetica-bold.ttf": "3f21475f6194f652352100145e154d3363e60cfdf2606698eca9619f42c7d76d",
    "Game/touchHLE_fonts/LiberationMono-Bold.ttf": "bd62a0672d0b9b6710b01df434c80ad54fa5f0835207eb7b17b7a761463067bb",
    "Game/touchHLE_fonts/LiberationMono-BoldItalic.ttf": "79451f3c09fe25116098853b7a2ca6e2436220ccc11af022979adbcf195be130",
    "Game/touchHLE_fonts/LiberationMono-Italic.ttf": "605c01c711b44480a7508d349dfbf3264e81fa43d69e61cfa7d10b86e764c4d1",
    "Game/touchHLE_fonts/LiberationMono-Regular.ttf": "f2b83c763e8afd21709333370bed4774337fae82267937e2b5aea7e2fbd922c1",
    "Game/touchHLE_fonts/LiberationSans-Bold.ttf": "788abee4c806d660e8aee46689dd8540cd4bb98da03dcc9d171ce3efd99a9173",
    "Game/touchHLE_fonts/LiberationSans-BoldItalic.ttf": "698da70fc191cc5f33ad4d6d3fe830fe4624b898ea2e3169955928b7c491f1ee",
    "Game/touchHLE_fonts/LiberationSans-Italic.ttf": "e5bae5c4cde31f22142753855f4f8fb86da6ff39955ed3c0a11248b0d16948b0",
    "Game/touchHLE_fonts/LiberationSans-Regular.ttf": "76d04c18ea243f426b7de1f3ad208e927008f961dc5945e5aad352d0dfde8ee8",
    "Game/touchHLE_fonts/LiberationSerif-Bold.ttf": "d754ba427cfe0bca54ae052384baa8f842da5bd6550ad4da024ac441e7a7d5ce",
    "Game/touchHLE_fonts/LiberationSerif-BoldItalic.ttf": "f17db8af71e24d2066b587546021d4f0b296be389512b658dec3c09affeb11a7",
    "Game/touchHLE_fonts/LiberationSerif-Italic.ttf": "0e3dea9f8d613e006ccfa62201f33e265d19167bd0907725c3e145368b04fc2e",
    "Game/touchHLE_fonts/LiberationSerif-Regular.ttf": "058ea80864aef09a23f45cbec2bb5400bc3dfbdea01c3f10538a21fcb497fb74",
    "Game/touchHLE_fonts/LICENSE.liberation": "1cfc9eab5a504c8d3496a2dd8f3efc7c5367e0910a038d9e678659473953c76a",
    "Game/touchHLE_fonts/LICENSE.noto": "88f117575237307bdd86a17ef15e21790fc9a662fe4dfb103ca1ca077f0d9982",
    "Game/touchHLE_fonts/NotoSansArabic-Bold.ttf": "ed2711b387750ae991b6a980b8dd16fdd65e6702b97e9f52adf3a8edf09ef4df",
    "Game/touchHLE_fonts/NotoSansArabic-Regular.ttf": "ceea25b464a656dc3b26849bab9356740401af62aedf1bfa8b7f0d9b75925b1b",
    "Game/touchHLE_fonts/NotoSansJP-Bold.otf": "1b0edfb500b73a4fa8a4fcaae1bbbd403994e08e73e3e0da37e70d3853f42c5f",
    "Game/touchHLE_fonts/NotoSansJP-Regular.otf": "dff723ba59d57d136764a04b9b2d03205544f7cd785a711442d6d2d085ac5073",
    "Game/touchHLE_fonts/NotoSansSC-Bold.otf": "c6cb5a93abaa9edc8ee7463b7ebb7f42d618d40e6ed2f7a5371c97b0b64767c0",
    "Game/touchHLE_fonts/NotoSansSC-Regular.otf": "faa6c9df652116dde789d351359f3d7e5d2285a2b2a1f04a2d7244df706d5ea9"
}
TREE_ASSETS = {
    "Assets/launcher/input-prompts/atlas.json": [
        "tools/pc-runtime/assets/input-prompts/atlas.json",
        "aa6d7b608f08b8c1b8663abf2403f6b8ad5f6d25262c91466be48f4c16efae0d"
    ],
    "Assets/launcher/input-prompts/atlas.png": [
        "tools/pc-runtime/assets/input-prompts/atlas.png",
        "a44974d636685dae67949cacd6056884f8a464045d8e75ae81295a89fcdba48e"
    ],
    "Assets/launcher/input-prompts/tutorial-atlas.json": [
        "tools/pc-runtime/assets/input-prompts/tutorial-atlas.json",
        "09b53445f7940c2fd46bdad7ec6c09c4f1f25452de97d63238624282583894f3"
    ],
    "Docs/PC-DISTRIBUTION-LAYOUT.md": [
        "dev-docs/PC-DISTRIBUTION-LAYOUT.md",
        "71760692bd948fb79759f1ace19b8ae1aff6a7be1cfe7bc89e085a8af9f4cbe5"
    ],
    "Game/res/overlay/deadspace_iphone.bin": [
        "res/overlay/deadspace_iphone.bin",
        "05713dc09dc6988c60a1d4e3f431c96c7d108f6c3d0cd7be278a3da3b277b81a"
    ],
    "Game/touchHLE_fonts/README.md": [
        "touchHLE_fonts/README.md",
        "0378e6b7f4aefe5c1151f3f14a94acdc34b55a26dacfc7df74338e1751d1c3c4"
    ],
    "Assets/launcher/DeadSpace.ico": [
        "tools/pc-runtime/assets/DeadSpace.ico",
        "49ae16d65f44e9181bf6f4a7039d0b7b5ca1bfa4725b93ce81fd950a52a3578c"
    ],
    "Assets/launcher/input-prompts/atlas-en.png": [
        "tools/pc-runtime/assets/input-prompts/atlas-en.png",
        "7cca01b352ce136ea4d7358d2a6e6e852cbacb3fcb338b8d7954c9356e800cd0"
    ],
    "Docs/PC-INSTALLER-DISTRIBUTION.md": [
        "dev-docs/PC-INSTALLER-DISTRIBUTION.md",
        "80d12e4c9d41b285ee25f6d3baededa01472c4ce74518c2432819269788f36b4"
    ],
    "Game/res/icon.png": [
        "res/icon.png",
        "ddfbe25584f16318cd24c9fa839881128912a037f6865a24f2d4a77434e5d553"
    ],
    "Game/res/icon_preview.png": [
        "res/icon_preview.png",
        "ddfbe25584f16318cd24c9fa839881128912a037f6865a24f2d4a77434e5d553"
    ],
    "Game/res/icon_unofficial.png": [
        "res/icon_unofficial.png",
        "ddfbe25584f16318cd24c9fa839881128912a037f6865a24f2d4a77434e5d553"
    ],
    "Game/res/overlay/deadspace_subtitles.sb": [
        "res/overlay/deadspace_subtitles.sb",
        "9724804c4ddc38f2996f2b9666e328c9dac6435845e73468a32f95fcd8968a7c"
    ],
    "Game/res/overlay/StoryChinese.ttf": [
        "res/overlay/StoryChinese.ttf",
        "df140c929d10307ca270de1161134d20bf1cc3b12aaee7b6df50ebfb4b8ceb2d"
    ],
    "Game/res/overlay/TitleChinese.ttf": [
        "res/overlay/TitleChinese.ttf",
        "c14c692b526830a48bfa7d946afb3beb350f078abad3cd67d245877fed52b751"
    ],
    "Game/touchHLE_fonts/NotoSansKR-Regular.otf": [
        "touchHLE_fonts/NotoSansKR-Regular.otf",
        "6bcb2a0703aa137e874fc2dffa85f6c21ba9a67fa329e81b8c801663af7e992a"
    ]
}
GENERATED = {
    "DeadSpace Launcher.exe", "Defaults/DeadSpace-Launcher.ini", "Docs/INSTALLER-README.txt",
    "Game/build-info.json", "Game/diagnostic-map.json", "Game/manifest.json",
    "Game/touchHLE.exe", "Game/touchHLE.pdb",
}
DEFAULTS = "Defaults/DeadSpace-Launcher.ini"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    sha = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            sha.update(block)
    return sha.hexdigest()


def json_to(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def pe_debug_info(path, codeview=False):
    with path.open("rb") as source:
        require(source.read(2) == b"MZ", f"{path.name} is missing its PE header")
        source.seek(0x3c)
        offset, = struct.unpack("<I", source.read(4))
        source.seek(offset)
        header = source.read(24)
        require(header[:4] == b"PE\x00\x00", f"{path.name} has an invalid PE signature")
        machine, count = struct.unpack_from("<HH", header, 4)
        require(machine == 0x8664, f"{path.name} is not x64")
        if not codeview:
            return None
        optional_length, = struct.unpack_from("<H", header, 20)
        optional = source.read(optional_length)
        require(len(optional) >= 168 and optional[:2] == b"\x0b\x02", "Expected PE32+ debug directory")
        debug_rva, debug_size = struct.unpack_from("<II", optional, 112 + 6 * 8)
        require(debug_rva and 28 <= debug_size <= 4096 and debug_size % 28 == 0,
                "Native runtime is missing its PE debug directory")
        sections = []
        for _ in range(count):
            item = source.read(40)
            virtual_size, address, raw_size, offset = struct.unpack_from("<IIII", item, 8)
            sections.append((virtual_size, address, raw_size, offset))
        raw = next((offset + debug_rva - address
                    for _, address, raw_size, offset in sections
                    if 0 <= debug_rva - address and debug_rva - address + debug_size <= raw_size), None)
        require(raw is not None, "PE debug records are outside the file's sections")
        source.seek(raw)
        entries = source.read(debug_size)
        for offset in range(0, debug_size, 28):
            kind, size, _, pointer = struct.unpack_from("<IIII", entries, offset + 12)
            if kind != 2 or size < 24:
                continue
            source.seek(pointer)
            record = source.read(24)
            if record[:4] == b"RSDS":
                return record[4:20], struct.unpack_from("<I", record, 20)[0]
    raise ValueError("No native CodeView RSDS record")


def read_pdb_identity(path):
    signature = b"Microsoft C/C++ MSF 7.00\r\n\x1aDS\x00\x00\x00"
    with path.open("rb") as stream:
        require(stream.read(len(signature)) == signature, "Expected the native MSVC PDB")
        block_size, _, block_count, directory_size, _, block_map = struct.unpack("<6I", stream.read(24))
        require(block_size in {512, 1024, 2048, 4096, 8192, 16384, 32768},
                "Unsupported PDB block size")
        require(block_count > 0 and block_count * block_size <= path.stat().st_size,
                "Incomplete PDB block extent")
        require(4 <= directory_size <= block_count * block_size and block_map < block_count,
                "Invalid PDB directory")
        directory_blocks = (directory_size + block_size - 1) // block_size
        stream.seek(block_map * block_size)
        indices = struct.unpack(f"<{directory_blocks}I", stream.read(directory_blocks * 4))
        directory = bytearray()
        for index in indices:
            require(index < block_count, "PDB directory block outside file")
            stream.seek(index * block_size)
            directory.extend(stream.read(block_size))
        stream_count, = struct.unpack_from("<I", directory)
        require(2 <= stream_count <= (directory_size - 4) // 4, "PDB Info stream missing")
        sizes = struct.unpack_from(f"<{stream_count}I", directory, 4)
        require(28 <= sizes[1] <= block_count * block_size, "Invalid PDB Info size")
        first_stream_blocks = 0 if sizes[0] == 0xffffffff else (sizes[0] + block_size - 1) // block_size
        info_block, = struct.unpack_from("<I", directory, (1 + stream_count + first_stream_blocks) * 4)
        require(info_block < block_count, "PDB Info block outside file")
        stream.seek(info_block * block_size)
        info = stream.read(28)
        return info[12:28], struct.unpack_from("<I", info, 8)[0]


def asset_seed(zip_path, repo, seed):
    with zipfile.ZipFile(zip_path) as public:
        members = {}
        for entry in public.infolist():
            name = entry.filename.replace("\\", "/")
            require(name not in members, "Duplicate entry in the public program ZIP")
            members[name] = entry
        hashes = {}
        for name, expected in PUBLIC_ASSETS.items():
            entry = members.get(name)
            require(entry is not None and not entry.is_dir(), f"Public R5.1 resource {name} missing")
            destination = seed / name
            destination.parent.mkdir(parents=True, exist_ok=True)
            with public.open(entry) as source, destination.open("xb") as output:
                shutil.copyfileobj(source, output)
            require(digest(destination) == expected, f"Public resource {name} changed")
            hashes[name] = expected
        default_entry = members.get(DEFAULTS)
        require(default_entry is not None and 0 < default_entry.file_size <= 8192, "Public factory defaults missing")
        template = public.read(default_entry).decode("utf-8-sig")
        default_path = seed / DEFAULTS
        default_path.parent.mkdir(parents=True, exist_ok=True)
        default_path.write_bytes(("\n".join(template.splitlines()) + "\n").encode("utf-8"))
        hashes[DEFAULTS] = digest(default_path)

    for name, (source, expected) in TREE_ASSETS.items():
        path = repo / source
        require(path.is_file() and not path.is_symlink() and digest(path) == expected,
                f"Frozen source asset {source} changed")
        destination = seed / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(path, destination)
        hashes[name] = expected

    info = seed / "Game/build-info.json"
    json_to(info, {"schema": 1, "original_game_included": False, "private_profiles_included": False})
    hashes["Game/build-info.json"] = digest(info)
    json_to(seed / "Game/manifest.json", {
        "schema": 1, "original_game_included": False, "private_profiles_included": False,
        "distribution_layout_schema": 2,
        "distribution_layout": {"schema": 2, "game": "Game", "assets": "Assets", "defaults": "Defaults", "docs": "Docs"},
        "default_documents_leaf": "DeadSpaceLegacy", "diagnostics_relative": "diagnostics",
        "files": hashes,
    })


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("repo", "public-zip", "launcher", "native", "pdb", "output", "evidence"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    repo, output = args.repo.resolve(), args.output.resolve()
    args.evidence.mkdir(exist_ok=True)
    require(subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo, text=True).strip() == NATIVE,
            "Unexpected frozen R6 build commit")
    require(subprocess.check_output(["git", "write-tree"], cwd=repo, text=True).strip() == TREE,
            "Native and launcher source tree does not match frozen R6")
    subprocess.run(["git", "-c", "core.autocrlf=true", "diff", "--quiet"], cwd=repo, check=True)
    metadata = Path(__file__).resolve().with_name("r6-diagnostic-map.json")
    require(digest(metadata) == MAP_SHA, "Diagnostic map differs from approved metadata")
    map_source = json.loads(metadata.read_text(encoding="utf-8"))["implementation_commit"]
    pe_debug_info(args.launcher)
    identity = pe_debug_info(args.native, codeview=True)
    require(identity == read_pdb_identity(args.pdb), "Runtime PE CodeView GUID/age and native PDB differ")

    seed = output.with_name(output.name + "-seed")
    require(not seed.exists() and not output.exists(), "Use a new isolated output and seed")
    seed.mkdir()
    asset_seed(args.public_zip, repo, seed)
    subprocess.run([sys.executable, str(repo / "tools/pc-installer/Stage-Program.py"),
                    "--source", str(seed), "--launcher", str(args.launcher.resolve()),
                    "--native", str(args.native.resolve()), "--pdb", str(args.pdb.resolve()),
                    "--diagnostic-map", str(metadata), "--repo", str(repo), "--output", str(output),
                    "--implementation-commit", NATIVE, "--release-label", STAGE_LABEL,
                    "--report", str(args.evidence / "stage-parameters.json")], check=True)

    defaults = output / DEFAULTS
    defaults.write_bytes(defaults.read_bytes().replace(b"\r\n", b"\n"))
    info_path = output / "Game/build-info.json"
    manifest_path = output / "Game/manifest.json"
    stamp = {
        "native_implementation_commit": NATIVE, "native_code_commit": NATIVE,
        "native_build_head": NATIVE, "diagnostic_map_implementation_commit": map_source,
        "launcher_implementation_commit": LAUNCHER, "installer_implementation_commit": LAUNCHER,
        "source_tree": TREE, "native_binary_reused": False,
        "native_pdb_sha256": digest(args.pdb), "native_pdb_guid": str(UUID(bytes_le=identity[0])),
        "native_pdb_age": identity[1], "final_acceptance": "hosted-synthetic-installer-validation",
    }
    info = json.loads(info_path.read_text(encoding="utf-8"))
    json_to(info_path, {**info, **stamp})
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    final_files = {path.relative_to(output).as_posix(): digest(path)
                   for path in sorted(output.rglob("*")) if path.is_file() and path != manifest_path}
    require(set(final_files) | {"Game/manifest.json"} == set(PUBLIC_ASSETS) | set(TREE_ASSETS) | GENERATED
            and len(final_files) == 79, "Rebuilt Lean program must contain exactly the 80 original roles")
    stable = dict(PUBLIC_ASSETS, **{name: value[1] for name, value in TREE_ASSETS.items()})
    require(all(final_files[name] == expected for name, expected in stable.items()),
            "A staged resource changed after copy")
    require(final_files["Game/diagnostic-map.json"] == MAP_SHA and final_files[DEFAULTS] == "d49cb8b446abfffef7f7fd8546fab0c8ca2f219b369602cf2377085c3fd9657d",
            "Staged map or factory defaults differ from the frozen R6 program")
    json_to(manifest_path, {**manifest, **stamp, "files": final_files})
    json_to(args.evidence / "STAGE-VERIFIED.json", {
        **stamp, "program_files": len(final_files) + 1, "public_same_bytes": len(PUBLIC_ASSETS),
        "r6_tracked_same_bytes": len(TREE_ASSETS), "launcher_sha256": final_files["DeadSpace Launcher.exe"],
        "runtime_sha256": final_files["Game/touchHLE.exe"], "map_sha256": MAP_SHA,
        "program_manifest_sha256": digest(manifest_path), "files": final_files,
    })


if __name__ == "__main__":
    main()
