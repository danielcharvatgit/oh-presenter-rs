#!/usr/bin/env python3
"""Build the packages supported by the current Windows, Linux, or macOS host."""

import argparse
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path


ROOT = Path(__file__).resolve().parent
VERSION_LINE = next(
    line for line in (ROOT / "Cargo.toml").read_text(encoding="utf-8").splitlines()
    if line.startswith("version")
)
VERSION = VERSION_LINE.split('"', 2)[1]
FP_BRANCH = "26.08"
FLATHUB = "https://dl.flathub.org/repo/flathub.flatpakrepo"
INNO_URL = "https://jrsoftware.org/download.php/is.exe"
FFMPEG_URL = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip"
APP = "oh-presenter-rs"
FFMPEG_DIR = ROOT / "packaging" / "windows" / "ffmpeg"
BOTTLES_APP_ID = "com.usebottles.bottles"


def cache_dir() -> Path:
    configured = os.environ.get("OH_PRESENTER_CACHE")
    if configured:
        return Path(configured).expanduser()
    if os.name == "nt":
        return Path(os.environ.get("LOCALAPPDATA", Path.home() / "AppData" / "Local")) / "oh-presenter"
    return Path.home() / ".cache" / "oh-presenter"


CACHE = cache_dir()
TARGET_DIR = Path(
    os.environ.get("CARGO_TARGET_DIR", CACHE / "target")
).expanduser()
if not TARGET_DIR.is_absolute():
    TARGET_DIR = ROOT / TARGET_DIR
ENV = os.environ.copy()
ENV["CARGO_TARGET_DIR"] = str(TARGET_DIR)


def run(
    args: list[str], *, env: dict[str, str] | None = None, cwd: Path = ROOT
) -> None:
    print("+", subprocess.list2cmdline(args), flush=True)
    subprocess.run(args, cwd=cwd, env=env, check=True)


def tool(name: str) -> str | None:
    return shutil.which(name)


def download(url: str, destination: Path) -> Path:
    destination.parent.mkdir(parents=True, exist_ok=True)
    if not destination.is_file():
        print(f"Downloading {url}")
        urllib.request.urlretrieve(url, destination)
    return destination


def copy(source: Path, destination: Path) -> None:
    if source.resolve() == destination.resolve():
        return
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source, destination)


def cargo_command(*args: str) -> None:
    cargo = tool("cargo")
    if not cargo:
        raise RuntimeError("cargo is required; install Rust from https://rustup.rs")
    run([cargo, *args], env=ENV)


def build_deb() -> None:
    cargo = tool("cargo")
    if not cargo:
        print("Skipping .deb: cargo is not installed.")
        return
    try:
        run([cargo, "deb", "--version"], env=ENV)
    except subprocess.CalledProcessError:
        print("Installing cargo-deb with cargo install.")
        cargo_command("install", "cargo-deb")
    cargo_command("deb")
    package = TARGET_DIR / "debian" / f"{APP}_{VERSION}-1_amd64.deb"
    copy(package, ROOT / "dist" / f"{APP}_v{VERSION}.deb")


def windows_target() -> str | None:
    if os.name == "nt":
        return None

    rustup = tool("rustup")
    linker = tool("x86_64-w64-mingw32-gcc")
    if not rustup:
        print("Skipping Windows .exe: rustup is unavailable to install the GNU target.")
        return None
    if not linker:
        print("Skipping Windows .exe: MinGW-w64 is missing (install the mingw-w64 toolchain).")
        return None

    target = "x86_64-pc-windows-gnu"
    installed = subprocess.run(
        [rustup, "target", "list", "--installed"],
        cwd=ROOT,
        text=True,
        capture_output=True,
        check=True,
    ).stdout.splitlines()
    if target not in installed:
        run([rustup, "target", "add", target])
    return target


def build_windows_exe() -> Path | None:
    cargo = tool("cargo")
    if not cargo:
        print("Skipping Windows .exe: cargo is not installed.")
        return None
    target = windows_target()
    if os.name != "nt" and target is None:
        return None

    args = [cargo, "build", "--release"]
    if target:
        args.extend(["--target", target])
    run(args, env=ENV)

    exe = TARGET_DIR / (target + "/" if target else "") / "release" / f"{APP}.exe"
    copy(exe, ROOT / "dist" / f"{APP}_v{VERSION}.exe")
    # Inno Setup resolves the executable relative to the repository's target directory.
    staged = ROOT / "target" / (target + "/" if target else "") / "release" / exe.name
    copy(exe, staged)
    return exe


def build_macos_executable() -> Path:
    cargo = tool("cargo")
    if not cargo:
        raise RuntimeError("cargo is required; install Rust from https://rustup.rs")
    if not tool("clang"):
        raise RuntimeError(
            "clang is required on macOS; install the Xcode Command Line Tools "
            "with `xcode-select --install`"
        )
    run([cargo, "build", "--release"], env=ENV)

    return TARGET_DIR / "release" / APP


def build_macos_package() -> None:
    pkgbuild = tool("pkgbuild")
    if not pkgbuild:
        raise RuntimeError(
            "pkgbuild is required on macOS; install the Xcode Command Line Tools."
        )

    executable = build_macos_executable()
    CACHE.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="oh-presenter-pkg-", dir=CACHE) as temporary:
        staging = Path(temporary)
        binary_dir = staging / "usr" / "local" / "bin"
        binary_dir.mkdir(parents=True)
        copy(executable, binary_dir / APP)
        output = ROOT / "dist" / f"{APP}_v{VERSION}.pkg"
        run([
            pkgbuild, "--root", str(staging), "--identifier", "cz.oh.Presenter",
            "--version", VERSION, "--install-location", "/", str(output),
        ])


def find_iscc(search_root: Path | None = None) -> Path | None:
    path = tool("ISCC.exe") or tool("iscc")
    if path:
        return Path(path)
    candidates = []
    if os.name == "nt":
        candidates.extend([
            Path(os.environ.get("ProgramFiles(x86)", "C:/Program Files (x86)")) / "Inno Setup 6" / "ISCC.exe",
            Path(os.environ.get("ProgramFiles", "C:/Program Files")) / "Inno Setup 6" / "ISCC.exe",
        ])
    if search_root and search_root.exists():
        candidates.extend(search_root.rglob("ISCC.exe"))
    return next((candidate for candidate in candidates if candidate.is_file()), None)


def find_bottles_iscc() -> tuple[str, Path, Path] | None:
    if platform.system() != "Linux":
        return None
    bottles_root = (
        Path.home() / ".var" / "app" / BOTTLES_APP_ID / "data" / "bottles" / "bottles"
    )
    if not bottles_root.is_dir():
        return None

    for candidate in sorted(bottles_root.rglob("ISCC.exe")):
        if not candidate.is_file():
            continue
        bottle_root = candidate.parent
        while bottle_root != bottles_root and bottle_root.parent != bottles_root:
            bottle_root = bottle_root.parent
        if bottle_root.parent == bottles_root and (bottle_root / "drive_c").is_dir():
            return bottle_root.name, candidate, bottle_root
    return None


def install_inno_setup() -> Path | None:
    if os.name == "nt":
        install_dir = CACHE / "Inno Setup 6"
        setup = download(INNO_URL, CACHE / "innosetup.exe")
        run([str(setup), "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-",
             f"/DIR={install_dir}"])
        return find_iscc(install_dir)

    wine = tool("wine")
    if not wine:
        print("Skipping Windows installer: neither native Windows nor Wine is available.")
        return None
    prefix = Path(os.environ.get("WINE_PREFIX", Path.home() / ".cache" / "oh-presenter-wine"))
    wine_env = ENV.copy()
    wine_env.update({
        "WINEPREFIX": str(prefix),
        "WINEDEBUG": "-all",
        "WINEDLLOVERRIDES": "mscoree,mshtml=",
    })
    install_dir = prefix / "drive_c" / "InnoSetup"
    iscc = find_iscc(prefix / "drive_c")
    if iscc:
        return iscc
    setup = download(INNO_URL, CACHE / "innosetup.exe")
    run([wine, str(setup), "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-",
         "/DIR=C:\\InnoSetup"], env=wine_env)
    if tool("wineserver"):
        run([tool("wineserver"), "-w"], env=wine_env)
    return find_iscc(install_dir)


def ensure_ffmpeg() -> bool:
    ffmpeg = FFMPEG_DIR / "ffmpeg.exe"
    ffplay = FFMPEG_DIR / "ffplay.exe"
    if ffmpeg.is_file() and ffplay.is_file():
        return True

    archive_path = download(FFMPEG_URL, CACHE / "ffmpeg.zip")
    with zipfile.ZipFile(archive_path) as archive:
        members = archive.namelist()
        names = {Path(member).name.lower(): member for member in members}
        required = ("ffmpeg.exe", "ffplay.exe")
        if any(name not in names for name in required):
            raise RuntimeError(f"Could not find ffmpeg.exe and ffplay.exe in {archive_path}")
        FFMPEG_DIR.mkdir(parents=True, exist_ok=True)
        for name in required:
            with archive.open(names[name]) as source, (FFMPEG_DIR / name).open("wb") as target:
                shutil.copyfileobj(source, target)
        license_file = next(
            (member for member in members if Path(member).name.lower().startswith("license")),
            None,
        )
        if license_file:
            with archive.open(license_file) as source, (FFMPEG_DIR / "LICENSE.txt").open("wb") as target:
                shutil.copyfileobj(source, target)
    return True


def build_windows_installer() -> None:
    flatpak = tool("flatpak")
    bottles_iscc = find_bottles_iscc() if flatpak else None
    if bottles_iscc:
        ensure_ffmpeg()
        bottle, iscc, bottle_root = bottles_iscc
        executable_path = "C:\\" + str(iscc.relative_to(bottle_root / "drive_c")).replace("/", "\\")
        iss_path = "Z:" + str((ROOT / "packaging" / "windows" / "oh-presenter.iss").resolve()).replace("/", "\\")
        run([
            flatpak, "run", "--command=bottles-cli", BOTTLES_APP_ID,
            "run", "-b", bottle, "-e", executable_path, "/Q", iss_path,
        ])
        installer = ROOT / "target" / "installer" / f"{APP}-setup_v{VERSION}.exe"
        copy(installer, ROOT / "dist" / f"{APP}-setup_v{VERSION}.exe")
        return

    iscc = find_iscc()
    if not iscc:
        iscc = install_inno_setup()
    if not iscc or not iscc.is_file():
        raise RuntimeError("Inno Setup was not found or could not be installed.")

    ensure_ffmpeg()
    if os.name == "nt":
        run([str(iscc), "/Q", "packaging/windows/oh-presenter.iss"])
    else:
        wine = tool("wine")
        winepath = tool("winepath")
        if not wine or not winepath:
            print("Skipping Windows installer: Wine or winepath is unavailable.")
            return
        prefix = Path(os.environ.get("WINE_PREFIX", Path.home() / ".cache" / "oh-presenter-wine"))
        wine_env = ENV.copy()
        wine_env.update({
            "WINEPREFIX": str(prefix),
            "WINEDEBUG": "-all",
            "WINEDLLOVERRIDES": "mscoree,mshtml=",
        })
        iss = subprocess.run(
            [winepath, "-w", "packaging/windows/oh-presenter.iss"],
            cwd=ROOT,
            env=wine_env,
            text=True,
            capture_output=True,
            check=True,
        ).stdout.strip()
        run([wine, str(iscc), "/Q", iss], env=wine_env)

    installer = ROOT / "target" / "installer" / f"{APP}-setup_v{VERSION}.exe"
    copy(installer, ROOT / "dist" / f"{APP}-setup_v{VERSION}.exe")


def build_flatpak() -> None:
    flatpak = tool("flatpak")
    if not flatpak:
        print("Skipping Flatpak: flatpak is not installed.")
        return
    python = sys.executable if sys.version_info >= (3, 11) else tool("python3.11")
    if not python:
        print("Skipping Flatpak: its source generator requires Python 3.11 or newer.")
        return

    run([flatpak, "remote-add", "--user", "--if-not-exists", "flathub", FLATHUB])
    refs = [
        f"org.freedesktop.Sdk//{FP_BRANCH}",
        f"org.freedesktop.Platform//{FP_BRANCH}",
        f"org.freedesktop.Sdk.Extension.rust-stable//{FP_BRANCH}",
        "org.flatpak.Builder",
    ]
    for ref in refs:
        result = subprocess.run(
            [flatpak, "info", ref], cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
        )
        if result.returncode:
            run([flatpak, "install", "--user", "-y", "--noninteractive", "flathub", ref])

    work = Path(os.environ.get(
        "FLATPAK_WORK", Path.home() / ".cache" / "oh-presenter-flatpak"
    )).expanduser()
    work.mkdir(parents=True, exist_ok=True)
    run([python, "packaging/flatpak/generate-cargo-sources.py"])
    run([
        flatpak, "run", "org.flatpak.Builder", "--user", "--install-deps-from=flathub",
        "--force-clean", "--disable-rofiles-fuse", f"--state-dir={work / 'state'}",
        f"--repo={work / 'repo'}", str(work / "build"),
        "packaging/flatpak/cz.oh.Presenter.yml",
    ])
    run([
        flatpak, "build-bundle", f"--runtime-repo={FLATHUB}", str(work / "repo"),
        f"dist/{APP}_v{VERSION}.flatpak", "cz.oh.Presenter",
    ])


def build_web() -> None:
    shell = tool("sh")
    if not shell:
        raise RuntimeError("sh is required to build the web edition.")
    run([shell, "build.sh"], env=ENV, cwd=ROOT / "web")
    web_dist = ROOT / "web" / "dist"
    archive_path = web_dist / f"{APP}-web.zip"
    with zipfile.ZipFile(archive_path, "w", zipfile.ZIP_DEFLATED) as archive:
        for path in web_dist.rglob("*"):
            if path.is_file() and path.suffix.lower() != ".zip":
                archive.write(path, path.relative_to(web_dist))


def build_windows() -> None:
    print("== Windows .exe")
    exe = build_windows_exe()
    if not exe:
        print("Skipping Windows installer: the Windows executable was not built.")
        return
    print("== Windows installer")
    try:
        build_windows_installer()
    except (OSError, subprocess.CalledProcessError) as error:
        print(f"Windows installer unavailable: {error}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--all", action="store_true",
        help="build all packages supported by this host, including the web edition",
    )
    options = parser.parse_args(argv)

    system = platform.system()
    if system not in {"Windows", "Linux", "Darwin"}:
        print(f"Unsupported build host: {system}. Use Windows, Linux, or macOS.", file=sys.stderr)
        return 2
    if not tool("cargo"):
        print("Rust's cargo command is required. Install Rust from https://rustup.rs.", file=sys.stderr)
        return 1

    (ROOT / "dist").mkdir(exist_ok=True)
    if system == "Linux":
        print("== .deb")
        build_deb()
        print("== flatpak")
        build_flatpak()
        if options.all:
            build_windows()
    elif system == "Windows":
        print("== Windows .exe")
        exe = build_windows_exe()
        if options.all and exe:
            print("== Windows installer")
            try:
                build_windows_installer()
            except (OSError, subprocess.CalledProcessError) as error:
                print(f"Windows installer unavailable: {error}")
    else:
        print("== macOS .pkg")
        build_macos_package()

    if options.all:
        print("== web")
        build_web()

    print("Done:")
    for artifact in sorted((ROOT / "dist").iterdir()):
        if artifact.is_file():
            print(f"  {artifact.name}")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, subprocess.CalledProcessError, RuntimeError) as error:
        print(f"Build failed: {error}", file=sys.stderr)
        raise SystemExit(1)
