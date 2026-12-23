#!/bin/sh
# Prepended to ci.sh only for projects with a reviewed Python lock.
set -eu
: "${SUNDANCER_OUTPUT_DIR:?Missing output directory}"
requested=$1
mode=$2
shift 2
command -v uv >/dev/null 2>&1 || { echo "Locked Python projects require uv on the worker PATH." >&2; exit 1; }
unset VIRTUAL_ENV CONDA_PREFIX PYTHONHOME PYTHONPATH UV_PROJECT UV_CONFIG_FILE UV_SYSTEM_PYTHON
unset UV_NO_SYNC UV_FROZEN UV_NO_INSTALL_PROJECT UV_NO_INSTALL_PACKAGE UV_NO_SOURCES UV_ONLY_GROUP
unset UV_PYTHON UV_PYTHON_PREFERENCE UV_PYTHON_DOWNLOADS UV_PROJECT_ENVIRONMENT
UV_PROJECT_ENVIRONMENT="$PWD/project/.venv"
export UV_PROJECT_ENVIRONMENT
case "$mode" in
    offline) export UV_OFFLINE=1 ;;
    online) unset UV_OFFLINE ;;
    *) exit 2 ;;
esac
(
    cd project
    test -f pyproject.toml && test -f uv.lock
    uv sync --locked --python "$requested" --no-python-downloads --no-config
)
export VIRTUAL_ENV="$UV_PROJECT_ENVIRONMENT"
export PATH="$VIRTUAL_ENV/bin:$PATH"
"$VIRTUAL_ENV/bin/python" -I -B - "$requested" <<'PY'
import hashlib
import importlib.metadata
import json
import os
import platform
from pathlib import Path
import re
import sys

actual = platform.python_version()
if not (actual == sys.argv[1] or actual.startswith(sys.argv[1] + ".")):
    sys.exit("Python version does not match the reviewed request")
packages = {}
for dist in importlib.metadata.distributions():
    name = re.sub(r"[-_.]+", "-", dist.metadata["Name"]).lower()
    if name in packages and packages[name] != dist.version:
        sys.exit("Conflicting package versions for " + name)
    packages[name] = dist.version
receipt = {
    "python": actual,
    "packages": packages,
    "lock_sha256": hashlib.sha256(Path("project/uv.lock").read_bytes()).hexdigest(),
}
(Path(os.environ["SUNDANCER_OUTPUT_DIR"]) / "dependencies.json").write_text(
    json.dumps(receipt, sort_keys=True) + "\n", encoding="utf-8"
)
PY
