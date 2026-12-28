"""Capture documentation-site images from checked-in tapes and stage them in site/public/assets.

The site never commits generated images: every figure is replayed from `examples/*.tape` against the
viewer built from the same revision, so screenshots match the code that the site documents.
"""
import argparse
import os
from pathlib import Path
import subprocess
import sys

root = Path(__file__).resolve().parent.parent
media = root / "media"
assets = root / "site" / "public" / "assets"

# Tapes beyond the appearance set, each writing named files into media/.
TAPES = [
    "minimal",
    "files-expanded",
    "files-collapsed",
    "statistics-after",
    "context-split-v2",
    "search-wide",
    "selection-wrapped",
    "hit-testing",
    "fixtures-unicode",
    "site-sticky",
    "site-theme-dark",
    # These require the viewer built with `--features syntax`.
    "site-hero",
    "site-inline-syntax",
    "site-tour",
    "syntax-raw-split",
    "syntax-after-split",
    "syntax-after-unified",
]

# Site name -> source path relative to the repository root.
FIGURES = {
    "minimal-unified.png": "media/minimal-unified.png",
    "minimal-split.png": "media/minimal-split.png",
    "unified.png": "media/aardvark-unified.png",
    "inline.png": "media/aardvark-inline.png",
    "split.png": "media/aardvark-split.png",
    "lines-only.png": "media/aardvark-lines-only.png",
    "no-numbers.png": "media/aardvark-no-numbers.png",
    "whitespace.png": "media/aardvark-whitespace.png",
    "mono.png": "media/aardvark-mono.png",
    "narrow-split.png": "media/aardvark-narrow-split.png",
    "narrow-wrapped.png": "media/aardvark-narrow-wrapped.png",
    "hero.png": "media/site-hero.png",
    "inline-syntax.png": "media/site-inline-syntax.png",
    "tour.gif": "media/site-tour.gif",
    "theme-dark.png": "media/site-theme-dark.png",
    "files-expanded.png": "media/files-expanded-v1.png",
    "files-collapsed.png": "media/files-collapsed-v1.png",
    "files-stats.png": "media/statistics-after-20261009.png",
    "context-folds.png": "media/context-split-v2.png",
    "search-before.png": "media/search-host-baseline-wide-20261009-v2.png",
    "search-matches.png": "media/search-host-after-wide-20261009-v2.png",
    "search-next.png": "media/search-host-next-wide-20261009-v2.png",
    "selection-wrapped.png": "media/selection-wrapped-after-01.png",
    "hit-testing.png": "media/hit-after-02.png",
    "unicode-unwrapped.png": "media/fixtures-unicode-split-before-wrap-compact.png",
    "unicode-wrapped.png": "media/fixtures-unicode-split-after-wrap-compact.png",
    "syntax-off.png": "media/syntax-raw-split-v1.png",
    "syntax-split.png": "media/syntax-after-split-v1.png",
    "syntax-unified.png": "media/syntax-after-unified-v1.png",
    "sticky-off.png": "media/site-sticky-off.png",
    "sticky-on.png": "media/site-sticky-on.png",
    "sticky-split.png": "media/site-sticky-split.png",
    "sticky-scroll.gif": "media/site-sticky.gif",
}

SIGNATURES = {".png": b"\x89PNG\r\n\x1a\n", ".gif": b"GIF8"}


def run(*command: str, env: dict[str, str] | None = None) -> None:
    print("+", " ".join(command), flush=True)
    subprocess.run(command, cwd=root, env=env, check=True)


def capture() -> None:
    media.mkdir(exist_ok=True)
    run("cargo", "build", "--example", "viewer", "--example", "minimal", "--features", "syntax",
        "--locked")
    examples = root / "target" / "debug" / "examples"
    env = os.environ.copy()
    # Tapes start in the PTY shell's directory, so executables are passed by absolute path.
    env["RATATUI_DIFF_VIEWER"] = str(examples / "viewer")
    env["RATATUI_DIFF_MINIMAL"] = str(examples / "minimal")
    run(sys.executable, "scripts/capture-appearance.py", env=env)
    for tape in TAPES:
        run(sys.executable, "scripts/capture.py", f"examples/{tape}.tape", env=env)


def stage() -> None:
    assets.mkdir(parents=True, exist_ok=True)
    problems = []
    for name, source in FIGURES.items():
        path = root / source
        if not path.is_file():
            problems.append(f"missing {source}")
            continue
        data = path.read_bytes()
        # Reject non-image bytes before they reach the site.
        if not data.startswith(SIGNATURES[path.suffix]):
            problems.append(f"{source} is not a {path.suffix} image")
            continue
        (assets / name).write_bytes(data)
    if problems:
        raise SystemExit("\n".join(problems))
    print(f"staged {len(FIGURES)} figures in {assets.relative_to(root)}")


def check(directory: Path) -> None:
    """Verify every figure in a built site still carries image bytes."""
    problems = []
    for name in FIGURES:
        path = directory / "assets" / name
        if not path.is_file():
            problems.append(f"missing {path}")
        elif not path.read_bytes().startswith(SIGNATURES[path.suffix]):
            problems.append(f"{path} is not a {path.suffix} image")
    if problems:
        raise SystemExit("\n".join(problems))
    print(f"verified {len(FIGURES)} figures in {directory}")


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument(
    "--no-capture", action="store_true", help="Stage existing media/ files without replaying tapes."
)
parser.add_argument("--check", type=Path, metavar="DIR", help="Only verify figures in a built site.")
arguments = parser.parse_args()
if arguments.check:
    check(arguments.check)
else:
    if not arguments.no_capture:
        capture()
    stage()
