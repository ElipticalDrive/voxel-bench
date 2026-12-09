#!/usr/bin/env python3
"""MultiRenderer installer for Linux and Windows (Python 3.9+, standard library only).

    python3 install.py                 a wizard: shows the state, asks what to do
                                       (Windows: `py install.py`; not the Microsoft Store's Python)
    python3 install.py install         prerequisites, sources, build, shortcuts
    python3 install.py update          new sources, rebuild
    python3 install.py uninstall       removes everything it put down
    python3 install.py reinstall       uninstall (keeping the prerequisites), then install
    python3 install.py status

Options: --yes (no questions; defaults), --source URL|PATH (default: the checkout this file is
in, else GitHub), --no-shortcut, --purge (uninstall: also your files in the data directory,
and the prerequisites this installer installed).

What it puts down (and removes again):
- the sources and their build under the data directory (`~/.local/share/multirenderer`,
  Windows `%LOCALAPPDATA%\\multirenderer`): generated builds compile against these sources
  with the Rust toolchain at run time, so both stay installed, and the shipped graphs are read
  from them;
- the program in `<data>/bin` with the shared libraries it runs on (the workspace's own and
  Rust's std, which the build links dynamically), linked as `~/.local/bin/multirenderer`
  (Windows: `<data>\\bin` on the user's PATH); the program starts in `<data>`;
- a desktop entry (Windows: a Start menu shortcut);
- the compiled-pipeline cache (`~/.cache/multirenderer`; Windows: inside `<data>`);
- prerequisites when missing, each only after asking: the Rust toolchain (rustup, with
  llvm-tools for profile-guided builds), a C compiler (Linux: the distribution's package;
  Windows: Visual Studio Build Tools with C++ and a Windows SDK; an existing Visual Studio is checked on disk and completed or repaired).
"""
import argparse
import hashlib
import io
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request
import zipfile
from pathlib import Path

GITHUB = "https://github.com/ElipticalDrive/voxel-bench"
WINDOWS = os.name == "nt"
EXE = "multirenderer.exe" if WINDOWS else "multirenderer"
HERE = Path(__file__).resolve().parent
VSWHERE = Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "Microsoft Visual Studio" / "Installer" / "vswhere.exe"
LINUX_CC = {"dnf": ["gcc"], "apt-get": ["build-essential"], "pacman": ["base-devel"], "zypper": ["gcc"]}


def env_dir(var, default):
    v = os.environ.get(var)
    return Path(v) if v else default


if WINDOWS:
    DATA = env_dir("LOCALAPPDATA", Path.home() / "AppData" / "Local") / "multirenderer"
    SHORTCUT = env_dir("APPDATA", Path.home() / "AppData" / "Roaming") / "Microsoft" / "Windows" / "Start Menu" / "Programs" / "MultiRenderer.lnk"
    LINK = None
else:
    DATA = env_dir("XDG_DATA_HOME", Path.home() / ".local" / "share") / "multirenderer"
    SHORTCUT = env_dir("XDG_DATA_HOME", Path.home() / ".local" / "share") / "applications" / "multirenderer.desktop"
    LINK = Path.home() / ".local" / "bin" / "multirenderer"
SRC, BIN, MANIFEST = DATA / "src", DATA / "bin", DATA / "install.json"
# Where the old installer (before the core and the parts became shared libraries) put the
# shipped plans; uninstall still removes the ones it put down.
OLD_PLANS = DATA / "plans"
# A shared library: what the build puts beside the program and what Rust's std is.
LIB = ("*.dll", "std-*.dll") if WINDOWS else ("lib*.so", "libstd-*.so")

YES = False


def say(msg):
    print(f"==> {msg}", flush=True)


def ask(question, default=True):
    if YES or not sys.stdin.isatty():
        return default
    hint = "[Y/n]" if default else "[y/N]"
    while True:
        a = input(f"{question} {hint} ").strip().lower()
        if not a:
            return default
        if a in ("y", "yes", "n", "no"):
            return a.startswith("y")


def run(*cmd, cwd=None, env=None, check=True):
    print("   $", " ".join(str(c) for c in cmd), flush=True)
    for attempt in range(20):
        try:
            r = subprocess.run([str(c) for c in cmd], cwd=cwd, env=env)
            break
        except PermissionError as e:
            # Windows: an executable still being replaced (a rustup update) is locked for a moment.
            if getattr(e, "winerror", None) != 32 or attempt == 19:
                raise
            time.sleep(0.5)
    if check and r.returncode:
        sys.exit(f"failed (exit {r.returncode}): {cmd[0]}")
    return r.returncode


def download(url, dest=None):
    """The bytes at `url` (into `dest` if given), retried a few times."""
    say(f"downloading {url}")
    for attempt in range(4):
        try:
            with urllib.request.urlopen(url, timeout=60) as r:
                data = r.read()
            break
        except OSError as e:
            if attempt == 3:
                sys.exit(f"download failed: {url}: {e}")
            say(f"retrying ({e})")
    if dest:
        Path(dest).write_bytes(data)
    return data


def load_manifest():
    try:
        return json.loads(MANIFEST.read_text())
    except (OSError, ValueError):
        return None


def save_manifest(m):
    MANIFEST.write_text(json.dumps(m, indent=1))


# --- the Rust toolchain ---------------------------------------------------------------------

def cargo_home():
    return env_dir("CARGO_HOME", Path.home() / ".cargo")


def tool(name):
    """A Rust tool: on PATH, else in the rustup install's bin directory."""
    found = shutil.which(name)
    if found:
        return Path(found)
    p = cargo_home() / "bin" / (name + (".exe" if WINDOWS else ""))
    return p if p.exists() else None


def host_triple():
    machine = platform.machine().lower()
    arch = {"amd64": "x86_64", "x86_64": "x86_64", "arm64": "aarch64", "aarch64": "aarch64"}.get(machine, machine)
    return f"{arch}-pc-windows-msvc" if WINDOWS else f"{arch}-unknown-linux-gnu"


def ensure_rust(m):
    if tool("cargo") is None:
        if not ask("No Rust toolchain found. Install it with rustup (into ~/.cargo, ~/.rustup)?"):
            sys.exit("a Rust toolchain is needed: https://rustup.rs")
        with tempfile.TemporaryDirectory() as t:
            init = Path(t) / ("rustup-init.exe" if WINDOWS else "rustup-init")
            download(f"https://static.rust-lang.org/rustup/dist/{host_triple()}/rustup-init{'.exe' if WINDOWS else ''}", init)
            init.chmod(0o755)
            run(init, "-y", "--profile", "minimal", "--default-toolchain", "stable")
        m["rustup"] = True
    if not tool("rustup"):
        say("Rust is not managed by rustup: make sure it is the version rust-toolchain.toml names and has llvm-tools (profile-guided builds)")


def pin_toolchain():
    """Installs the toolchain the fetched tree pins (`rust-toolchain.toml`: version, llvm-tools,
    targets); cargo run in that tree, by the installer or for the compiled pipelines, uses it."""
    rustup = tool("rustup")
    if rustup:
        # No self-update here: on Windows it rewrites the cargo.exe proxy in the background, and
        # the build started right after found it locked (WinError 32).
        run(rustup, "toolchain", "install", "--no-self-update", cwd=SRC)


# --- a C compiler --------------------------------------------------------------------------
#
# On Windows the build needs, in the Visual Studio instance cargo picks (the newest one with the
# C++ tools): link.exe and a Windows SDK's libraries. Each is checked on disk, since an instance
# can be registered and still lack them (a part not chosen, an install cut short).

VC_TOOLS = "Microsoft.VisualStudio.Component.VC.Tools.x86.x64"
WIN_SDK = "Microsoft.VisualStudio.Component.Windows11SDK.22621"
# The Visual Studio installer's exit codes worth explaining (learn.microsoft.com, "command-line
# parameter ... error codes").
VS_EXIT = {
    1001: "the Visual Studio Installer is already running: close it and run this again",
    1003: "Visual Studio is in use: close it and run this again",
    1618: "another installation is in progress: wait for it, then run this again",
    5004: "the Visual Studio Installer was cancelled",
    5007: "the Visual Studio Installer needs administrator rights: allow its prompt, or run this from an administrator terminal",
    8006: "Visual Studio processes are running: close them and run this again",
}
RESTART = (1641, 3010)


def msvc_dirs():
    """The host and target directory names of MSVC's bin and the SDK's lib for this machine."""
    arm = host_triple().startswith("aarch64")
    return ("HostARM64", "arm64") if arm else ("Hostx64", "x64")


def vs_instances():
    """Every Visual Studio instance vswhere knows, incomplete ones too, newest first:
    [{path, name, complete}]."""
    if not VSWHERE.exists():
        return []
    r = subprocess.run([str(VSWHERE), "-all", "-products", "*", "-sort", "-format", "json", "-utf8"],
                       capture_output=True, text=True, encoding="utf-8", errors="replace")
    try:
        found = json.loads(r.stdout or "[]")
    except ValueError:
        return []
    return [{"path": i.get("installationPath", ""), "name": i.get("displayName") or i.get("productId", "Visual Studio"),
             "complete": bool(i.get("isComplete", True))} for i in found if i.get("installationPath")]


def version_key(p):
    return tuple(int(x) if x.isdigit() else 0 for x in p.name.split("."))


def vc_missing(path):
    """What the newest MSVC toolset in this instance lacks for the build ([] = nothing)."""
    host, target = msvc_dirs()
    tools = sorted((Path(path) / "VC" / "Tools" / "MSVC").glob("*"), key=version_key, reverse=True)
    if not tools:
        return ["the C++ tools (MSVC)"]
    newest = tools[0]
    missing = []
    if not (newest / "bin" / host / target / "link.exe").exists():
        missing.append(f"the C++ linker (link.exe in {newest / 'bin' / host / target})")
    return missing


def kits_root():
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows Kits\Installed Roots", 0,
                            winreg.KEY_READ | winreg.KEY_WOW64_32KEY) as k:
            return Path(winreg.QueryValueEx(k, "KitsRoot10")[0])
    except (ImportError, OSError):
        return Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "Windows Kits" / "10"


def sdk_missing(root=None):
    """Whether a Windows 10/11 SDK with this machine's libraries is installed ([] = yes)."""
    _, target = msvc_dirs()
    lib = (root or kits_root()) / "Lib"
    for v in sorted(lib.glob("10.*"), key=version_key, reverse=True):
        if (v / "um" / target / "kernel32.lib").exists() and (v / "ucrt" / target / "ucrt.lib").exists():
            return []
    return [f"a Windows SDK (kernel32.lib, ucrt.lib under {lib})"]


def vs_state():
    """(the instance to build with or to complete, what it and the SDK lack, broken instances).
    The instance is the newest complete one with C++ tools (the one cargo picks), else the
    newest complete one, else None."""
    insts = vs_instances()
    done = [i for i in insts if i["complete"]]
    with_vc = [i for i in done if (Path(i["path"]) / "VC" / "Tools" / "MSVC").is_dir()]
    pick = (with_vc or done or [None])[0]
    missing = (vc_missing(pick["path"]) if pick else ["Visual Studio or its Build Tools"]) + sdk_missing()
    return pick, missing, [i for i in insts if not i["complete"]]


def vs_installer(*cmd):
    """Runs the Visual Studio installer (shown, no questions); stops with the reason if it fails."""
    rc = run(*cmd, "--passive", "--norestart", check=False)
    if rc in RESTART:
        say("Windows wants a restart for the C++ tools; if the build fails, restart and run this again")
    elif rc:
        sys.exit(f"the Visual Studio Installer failed (exit {rc}): {VS_EXIT.get(rc, 'see its log in %TEMP% (dd_*.log)')}")


def msvc_report(pick, missing, broken):
    lines = [f"  using {pick['name']} at {pick['path']}" if pick else "  no complete Visual Studio instance"]
    lines += [f"  missing: {m}" for m in missing]
    lines += [f"  incomplete: {b['name']} at {b['path']} (repair or remove it in the Visual Studio Installer)" for b in broken]
    return "\n".join(lines)


def ensure_msvc(m):
    pick, missing, broken = vs_state()
    if not missing:
        return
    setup = VSWHERE.parent / "setup.exe"
    if broken and not pick:
        b = broken[0]
        if ask(f"{b['name']} at {b['path']} is installed only partly (an install cut short). Repair it?"):
            vs_installer(setup, "repair", "--installPath", b["path"])
            pick, missing, broken = vs_state()
    if missing and pick:
        adds = [VC_TOOLS] if any("MSVC" in x or "link.exe" in x for x in missing) else []
        adds += [WIN_SDK] if any("Windows SDK" in x for x in missing) else []
        if not ask(f"{pick['name']} at {pick['path']} lacks parts the build needs:\n{msvc_report(pick, missing, [])}\nAdd them?"):
            sys.exit("the C++ tools and a Windows SDK are needed")
        vs_installer(setup, "modify", "--installPath", pick["path"], *sum((["--add", p] for p in adds), []))
        m.setdefault("vs_added", []).extend(a for a in adds if a not in m.get("vs_added", []))
        m["vs_path"] = pick["path"]
    elif missing:
        if not ask("No C++ build tools found. Install Visual Studio Build Tools (C++, Windows SDK; several GB, asks for administrator)?"):
            sys.exit("C++ build tools are needed: https://visualstudio.microsoft.com/visual-cpp-build-tools/")
        with tempfile.TemporaryDirectory() as t:
            boot = Path(t) / "vs_buildtools.exe"
            download("https://aka.ms/vs/17/release/vs_buildtools.exe", boot)
            vs_installer(boot, "--wait", "--nocache", "--add", "Microsoft.VisualStudio.Workload.VCTools",
                         "--add", WIN_SDK, "--includeRecommended")
        m["vs_installed"] = (vs_state()[0] or {}).get("path")
    pick, missing, broken = vs_state()
    if missing:
        sys.exit("the C++ build tools are still incomplete:\n" + msvc_report(pick, missing, broken)
                 + "\nOpen the Visual Studio Installer, choose Modify, and add \"Desktop development with C++\" with"
                 " a Windows 11 SDK; then run this again")


def ensure_cc(m):
    if WINDOWS:
        return ensure_msvc(m)
    if not (shutil.which("cc") or shutil.which("gcc") or shutil.which("clang")):
        pm = next((p for p in LINUX_CC if shutil.which(p)), None)
        if pm is None:
            sys.exit("no C compiler found; install gcc or clang with your package manager")
        pkgs = LINUX_CC[pm]
        verb = {"pacman": ["-S", "--needed", "--noconfirm"], "zypper": ["install", "-y"]}.get(pm, ["install", "-y"])
        if not ask(f"No C compiler found. Install {' '.join(pkgs)} with sudo {pm}?"):
            sys.exit("a C compiler is needed")
        run("sudo", pm, *verb, *pkgs)
        m["packages"] = {"manager": pm, "names": pkgs}


def wsl():
    """Whether this Linux is WSL (its kernel says so)."""
    try:
        return not WINDOWS and "microsoft" in Path("/proc/sys/kernel/osrelease").read_text().lower()
    except OSError:
        return False


def warn_wsl():
    if not wsl():
        return
    display = os.environ.get("WAYLAND_DISPLAY") or os.environ.get("DISPLAY")
    say("this is WSL. Installing on Windows itself is better: run `py install.py` from a Windows terminal "
        "(the GPU is used directly there; in WSL it goes through Mesa's D3D12 layer, slower and with fewer features).")
    if not display:
        say("WSL has no graphical session here (neither WAYLAND_DISPLAY nor DISPLAY is set), so the GUI cannot open; "
            "benchmarks (`multirenderer run`) still work. WSLg brings one: `wsl --update` in Windows, then `wsl --shutdown` and reopen.")
    if not ask("Install in WSL anyway?"):
        sys.exit("stopped; run the installer on Windows")


# --- sources ---------------------------------------------------------------------------------

def default_source():
    return str(HERE) if (HERE / "Cargo.toml").exists() and (HERE / "src" / "main.rs").exists() else GITHUB


def is_url(s):
    return "://" in s or s.startswith("git@")


def fetch(m):
    """Puts the sources into SRC (keeping SRC/target for incremental rebuilds)."""
    source = m["source"]
    if is_url(source):
        if shutil.which("git") and (SRC / ".git").exists():
            run("git", "-C", SRC, "pull", "--ff-only")
        elif shutil.which("git") and not SRC.exists():
            run("git", "clone", "--depth", "1", source, SRC)
        else:
            if "github.com" not in source:
                sys.exit("without git only GitHub sources can be fetched (as an archive)")
            url = source.removesuffix(".git").rstrip("/") + "/archive/refs/heads/main.zip"
            z = zipfile.ZipFile(io.BytesIO(download(url)))
            clear_sources()
            top = z.namelist()[0].split("/")[0] + "/"
            for info in z.infolist():
                rel = info.filename[len(top):]
                if rel and not info.is_dir():
                    dest = SRC / rel
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    dest.write_bytes(z.read(info))
    else:
        src = Path(source)
        if shutil.which("git") and (src / ".git").exists():
            # Tracked and new files of the working tree, as they are now (uncommitted edits too).
            out = subprocess.run(["git", "-C", src, "ls-files", "-z", "--cached", "--others", "--exclude-standard"], capture_output=True, check=True).stdout
            files = [f for f in out.decode().split("\0") if f and (src / f).is_file()]
        else:
            files = [str(p.relative_to(src)) for p in src.rglob("*") if p.is_file() and p.relative_to(src).parts[0] not in ("target", ".git")]
        say(f"copying {len(files)} files from {src}")
        clear_sources()
        for f in files:
            dest = SRC / f
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src / f, dest)


def clear_sources():
    SRC.mkdir(parents=True, exist_ok=True)
    for p in SRC.iterdir():
        if p.name != "target":
            shutil.rmtree(p) if p.is_dir() and not p.is_symlink() else p.unlink()


def build(m):
    cargo = tool("cargo")
    env = dict(os.environ, PATH=f"{cargo.parent}{os.pathsep}{os.environ.get('PATH', '')}")
    # The build's expected time, from the times of its earlier runs kept under SRC/target
    # (scripts/checktimes.py of the sources; older sources lack it: nothing said).
    sys.path.insert(0, str(SRC / "scripts"))
    try:
        import checktimes
    except ImportError:
        checktimes = None
    finally:
        sys.path.remove(str(SRC / "scripts"))
    began = checktimes.ahead("install build", say) if checktimes else None
    rc = run(cargo, "build", "--release", "--locked", cwd=SRC, env=env, check=False)
    if checktimes:
        checktimes.behind("install build", began, rc == 0)
    if rc:
        if WINDOWS:
            pick, missing, broken = vs_state()
            sys.exit(f"the build failed (exit {rc}). The C++ tools as found:\n" + msvc_report(pick, missing, broken)
                     + ("\nNothing seems missing; if Windows asked for a restart, restart and run this again." if not missing else ""))
        sys.exit(f"the build failed (exit {rc})")
    try:
        put_program(env)
    except PermissionError:
        sys.exit(f"cannot replace the files in {BIN}: close MultiRenderer and run this again")
    if shutil.which("git") and (SRC / ".git").exists():
        m["commit"] = subprocess.run(["git", "-C", SRC, "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()


def put_program(env):
    """Copies the program and every shared library it runs on into BIN: the workspace's libraries
    the build put beside it, and Rust's std from the toolchain the tree pins (the program finds
    them beside itself: Windows looks there first, on Linux the binary's search path holds it)."""
    out = SRC / "target" / "release"
    std_dir = subprocess.run([str(tool("rustc")), "--print", "target-libdir"], cwd=SRC, env=env,
                             capture_output=True, text=True, check=True).stdout.strip()
    std = sorted(Path(std_dir).glob(LIB[1]))
    if not std:
        sys.exit(f"Rust's std as a shared library ({LIB[1]}) is not in {std_dir}")
    files = [out / EXE] + sorted(out.glob(LIB[0])) + std
    BIN.mkdir(parents=True, exist_ok=True)
    for old in BIN.glob(LIB[0]):
        old.unlink()
    for f in files:
        shutil.copy2(f, BIN / f.name)
    say(f"put {', '.join(f.name for f in files)} into {BIN}")


def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


# --- shortcuts -------------------------------------------------------------------------------

def shortcuts(m):
    exe = BIN / EXE
    SHORTCUT.parent.mkdir(parents=True, exist_ok=True)
    if WINDOWS:
        add_to_path(BIN)
        ps = (f"$s = (New-Object -ComObject WScript.Shell).CreateShortcut('{SHORTCUT}'); $s.TargetPath = '{exe}'; "
              f"$s.WorkingDirectory = '{DATA}'; $s.Description = 'Voxel renderer test bench'; $s.Save()")
        run("powershell", "-NoProfile", "-Command", ps)
        return
    LINK.parent.mkdir(parents=True, exist_ok=True)
    if LINK.is_symlink() or LINK.exists():
        LINK.unlink()
    LINK.symlink_to(exe)
    if str(LINK.parent) not in os.environ.get("PATH", "").split(os.pathsep):
        say(f"{LINK.parent} is not on your PATH; add it to run `multirenderer` from a shell")
    # A desktop session may not have rustup's PATH: name the toolchain for compiled pipelines.
    cargo, rustc = tool("cargo"), tool("rustc")
    SHORTCUT.write_text(
        "[Desktop Entry]\nType=Application\nName=MultiRenderer\nComment=Voxel renderer test bench\n"
        f"Exec=env CARGO={cargo} RUSTC={rustc} {exe}\nPath={DATA}\nIcon=applications-graphics\n"
        "Terminal=false\nCategories=Graphics;Development;\n")
    if shutil.which("update-desktop-database"):
        subprocess.run(["update-desktop-database", str(SHORTCUT.parent)], capture_output=True)


def user_path(edit):
    """Reads and optionally rewrites the user's PATH (Windows registry), telling running programs."""
    import ctypes
    import winreg
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, "Environment", 0, winreg.KEY_READ | winreg.KEY_WRITE) as k:
        try:
            value, kind = winreg.QueryValueEx(k, "Path")
        except FileNotFoundError:
            value, kind = "", winreg.REG_EXPAND_SZ
        parts = [p for p in value.split(";") if p]
        new = edit(parts)
        if new != parts:
            winreg.SetValueEx(k, "Path", 0, kind, ";".join(new))
            ctypes.windll.user32.SendMessageTimeoutW(0xFFFF, 0x1A, 0, "Environment", 2, 5000, None)


def add_to_path(d):
    user_path(lambda parts: parts if str(d) in parts else parts + [str(d)])


def remove_from_path(d):
    user_path(lambda parts: [p for p in parts if p != str(d)])


def refuse_store_python():
    """Stops if this is the Microsoft Store's Python. It writes everything under AppData (the
    data directory, %TEMP%) into a private copy that only it can see, so cargo, rustup-init
    and Windows find nothing there. Detected by where a probe directory really lands."""
    if not WINDOWS:
        return
    base = DATA.parent
    base.mkdir(parents=True, exist_ok=True)
    probe = tempfile.mkdtemp(prefix="multirenderer-probe-", dir=base)
    try:
        real = os.path.realpath(probe)
    finally:
        os.rmdir(probe)
    if "\\packages\\" in real.lower() and "\\localcache\\" in real.lower():
        sys.exit(f"This Python is the Microsoft Store build ({sys.executable}).\n"
                 f"It writes files under {base} into a private folder that other programs cannot see\n"
                 f"(a probe went to {Path(real).parent}), so the build would fail.\n"
                 "Install Python from python.org (for example `winget install Python.Python.3.13`),\n"
                 "then run the installer with the launcher it brings: py install.py")


# --- commands --------------------------------------------------------------------------------

def install(args):
    refuse_store_python()
    m = load_manifest()
    if m:
        say(f"already installed (from {m['source']}); updating instead")
        return update(args)
    m = {"version": 1, "source": args.source or default_source()}
    if not is_url(m["source"]):
        m["source"] = str(Path(m["source"]).resolve())
    say(f"installing MultiRenderer from {m['source']} into {DATA}")
    DATA.mkdir(parents=True, exist_ok=True)
    save_manifest(m)  # from here on uninstall can clean up whatever follows
    warn_wsl()
    ensure_cc(m)
    save_manifest(m)
    ensure_rust(m)
    save_manifest(m)
    fetch(m)
    pin_toolchain()
    build(m)
    m["shortcut"] = not args.no_shortcut
    save_manifest(m)
    if m["shortcut"]:
        shortcuts(m)
    save_manifest(m)
    say(f"installed: {BIN / EXE}" + (" (open a new terminal for the PATH)" if WINDOWS else ""))


def update(args):
    refuse_store_python()
    m = load_manifest()
    if not m:
        sys.exit("not installed")
    if args.source:
        m["source"] = args.source if is_url(args.source) else str(Path(args.source).resolve())
    say(f"updating from {m['source']}")
    ensure_cc(m)
    ensure_rust(m)
    save_manifest(m)
    fetch(m)
    pin_toolchain()
    build(m)
    if m.get("shortcut"):
        shortcuts(m)
    save_manifest(m)
    say("updated")


def uninstall(args):
    m = load_manifest()
    if not m:
        sys.exit(f"not installed (no {MANIFEST})")
    keep_user = not args.purge and not ask(f"Also remove your files in {DATA}?", default=False)
    say("removing MultiRenderer")
    if WINDOWS:
        remove_from_path(BIN)
    elif LINK.is_symlink() and LINK.resolve() == (BIN / EXE).resolve():
        LINK.unlink()
    if SHORTCUT.exists():
        SHORTCUT.unlink()
        if not WINDOWS and shutil.which("update-desktop-database"):
            subprocess.run(["update-desktop-database", str(SHORTCUT.parent)], capture_output=True)
    for d in (SRC, BIN):
        if d.exists():
            shutil.rmtree(d, ignore_errors=WINDOWS)
            if d.exists():
                say(f"could not remove {d} entirely (in use?)")
    shipped = m.get("plans", {})
    for p in OLD_PLANS.glob("*.toml") if OLD_PLANS.exists() else []:
        if not keep_user or shipped.get(p.name) == digest(p):
            p.unlink()
    MANIFEST.unlink()
    if not keep_user:
        for p in DATA.iterdir():
            shutil.rmtree(p, ignore_errors=True) if p.is_dir() else p.unlink()
    if not getattr(args, "keep_prerequisites", False):
        remove_prerequisites(m, args.purge)
    for d in (OLD_PLANS, DATA):
        try:
            d.rmdir()
        except OSError:
            pass
    if DATA.exists():
        say(f"kept your files in {DATA}")
    say("uninstalled")


def remove_prerequisites(m, purge):
    if m.get("rustup") and tool("rustup") and (purge or ask("The Rust toolchain was installed for MultiRenderer. Remove it (rustup self uninstall)?", default=False)):
        run(tool("rustup"), "self", "uninstall", "-y", check=False)
    if WINDOWS:
        setup = VSWHERE.parent / "setup.exe"
        if m.get("vs_installed") and (purge or ask("Visual Studio Build Tools were installed for MultiRenderer. Remove them?", default=False)):
            run(setup, "uninstall", "--installPath", m["vs_installed"], "--passive", "--norestart", check=False)
        elif m.get("vs_added") and (purge or ask("C++ parts were added to Visual Studio for MultiRenderer. Remove them?", default=False)):
            run(setup, "modify", "--installPath", m["vs_path"], *sum((["--remove", p] for p in m["vs_added"]), []), "--passive", "--norestart", check=False)
    elif m.get("packages"):
        pm, names = m["packages"]["manager"], m["packages"]["names"]
        if purge or ask(f"{' '.join(names)} was installed for MultiRenderer. Remove it with sudo {pm}?", default=False):
            verb = {"pacman": ["-Rs", "--noconfirm"], "zypper": ["remove", "-y"], "apt-get": ["remove", "-y"]}.get(pm, ["remove", "-y"])
            run("sudo", pm, *verb, *names, check=False)


def reinstall(args):
    if load_manifest():
        args.keep_prerequisites = True
        uninstall(args)
    install(args)


def status(_args=None):
    m = load_manifest()
    print(f"MultiRenderer: {'installed' if m else 'not installed'}" + (f" from {m['source']}" + (f" at {m['commit']}" if m.get("commit") else "") if m else ""))
    print(f"  data      {DATA}")
    cargo = tool("cargo")
    print(f"  cargo     {cargo or 'missing'}")
    if WINDOWS:
        pick, missing, broken = vs_state()
        print(f"  C++       {'ok' if not missing else 'incomplete'}  {pick['path'] if pick else ''}")
        if missing or broken:
            print(msvc_report(pick, missing, broken))
    else:
        print(f"  cc        {shutil.which('cc') or shutil.which('gcc') or shutil.which('clang') or 'missing'}")
    return m


def wizard(args):
    m = status()
    choices = ["update", "reinstall", "uninstall", "quit"] if m else ["install", "quit"]
    while True:
        a = input(f"What now? ({' / '.join(choices)}) ").strip().lower()
        hit = [c for c in choices if a and c.startswith(a)]
        if len(hit) == 1:
            break
    {"install": install, "update": update, "uninstall": uninstall, "reinstall": reinstall,
     "quit": lambda _a: None}[hit[0]](args)


def main():
    global YES
    p = argparse.ArgumentParser(description="Install, update or remove MultiRenderer.")
    p.add_argument("command", nargs="?", choices=["install", "update", "uninstall", "reinstall", "status"])
    p.add_argument("--yes", "-y", action="store_true", help="no questions; take the defaults")
    p.add_argument("--source", help=f"git URL or local directory (default: this checkout, else {GITHUB})")
    p.add_argument("--no-shortcut", action="store_true", help="no desktop entry / Start menu shortcut or PATH entry")
    p.add_argument("--purge", action="store_true", help="uninstall: also your files in the data directory, and prerequisites this installed")
    args = p.parse_args()
    YES = args.yes
    if args.command is None:
        if sys.stdin.isatty() and not YES:
            return wizard(args)
        args.command = "status"
    {"install": install, "update": update, "uninstall": uninstall, "reinstall": reinstall,
     "status": status}[args.command](args)


if __name__ == "__main__":
    main()
