from __future__ import annotations

import asyncio
import os
import sys
from pathlib import Path

from rcord_bot import Interaction, RcordApi

from . import migrate_echo
from .app import Nex, startup_logger
from .core.config import Settings, SettingsError, merged_environment
from .core.instance import EXIT_CONFIG
from .core.toolchain import probe_environment, report


def sdk_ready() -> bool:
    return hasattr(RcordApi, "official_ai") and hasattr(Interaction, "in_dm")


def doctor() -> int:
    try:
        environ = merged_environment(os.environ, Path.cwd())
    except SettingsError as error:
        startup_logger().error("%s", error)
        return EXIT_CONFIG
    tools = probe_environment(environ)
    sys.stdout.write("\n".join([*report(tools), ""]))
    return 1 if tools.missing_packages else 0


def main() -> int:
    if sys.argv[1:2] == ["migrate-echo"]:
        return migrate_echo.main(sys.argv[2:])
    if sys.argv[1:2] == ["doctor"]:
        return doctor()
    if not sdk_ready():
        startup_logger().error("the installed rcord_bot SDK is older than this Nex: reinstall it from the repository (python -m pip install --force-reinstall sdk/python, or ./run-nex.ps1 -Reinstall)")
        return EXIT_CONFIG
    try:
        settings = Settings.from_env(merged_environment(os.environ, Path.cwd()))
    except SettingsError as error:
        startup_logger().error("%s", error)
        return EXIT_CONFIG
    try:
        return asyncio.run(Nex(settings).run())
    except KeyboardInterrupt:
        return 0


if __name__ == "__main__":
    sys.exit(main())
