from __future__ import annotations

import asyncio
import os
import sys
from pathlib import Path

from .app import Nex, startup_logger
from .core.config import Settings, SettingsError, merged_environment
from .core.instance import EXIT_CONFIG


def main() -> int:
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
