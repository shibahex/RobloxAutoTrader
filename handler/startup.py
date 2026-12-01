"""Fixes for the packaged (PyInstaller) build. Run before anything else."""

import os
import sys
import warnings


def restore_child_library_path(environ=os.environ, frozen=None):
    """
    The packaged Linux build points LD_LIBRARY_PATH at its own bundled
    libraries. Programs the bot starts (sh to clear the screen, Firefox,
    Waydroid...) inherit that and can crash, e.g. "sh: symbol lookup error".
    Put back the user's own value (PyInstaller saves it as LD_LIBRARY_PATH_ORIG).
    The bot itself keeps working: the library path is only read when a
    program starts.
    """
    if frozen is None:
        frozen = getattr(sys, "frozen", False)
    if not frozen:
        return
    original = environ.get("LD_LIBRARY_PATH_ORIG")
    if original is not None:
        environ["LD_LIBRARY_PATH"] = original
    else:
        environ.pop("LD_LIBRARY_PATH", None)


def use_requested_output_encoding(environ=os.environ, frozen=None):
    """
    The packaged build ignores PYTHONIOENCODING, which the web page sets to read
    the bot's output. Without it, Windows can't print some item names.
    """
    if frozen is None:
        frozen = getattr(sys, "frozen", False)
    encoding = environ.get("PYTHONIOENCODING")
    if not frozen or not encoding:
        return
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding=encoding, errors="replace")


def hide_library_warnings():
    # selenium-wire still uses pkg_resources; the warning isn't ours to fix
    warnings.filterwarnings(
        "ignore", message="pkg_resources is deprecated", category=UserWarning
    )


restore_child_library_path()
use_requested_output_encoding()
hide_library_warnings()
