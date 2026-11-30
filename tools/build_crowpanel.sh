#!/usr/bin/env bash
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
lib="$root/target/esp/crowpanel-lgfx"
rev=5438181440c71cf30bbdc347b0b1597ae3ebf77d
if [[ ! -d "$lib" ]]; then
    git clone --depth 1 --branch 1.2.7 https://github.com/lovyan03/LovyanGFX.git "$lib"
fi
[[ "$(git -C "$lib" rev-parse HEAD)" == "$rev" ]] || { echo "Unexpected LovyanGFX revision" >&2; exit 1; }
export IDF_PATH="$root/target/esp/esp-idf" IDF_TOOLS_PATH="$root/target/esp/tools"
export IDF_PYTHON_ENV_PATH="$IDF_TOOLS_PATH/python_env/idf5.4_py3.12_env"
export PATH="$IDF_PYTHON_ENV_PATH/bin:$PATH"
set +u
source "$IDF_PATH/export.sh" >/dev/null
cd "$root/firmware/crowpanel"
idf.py -B "$root/target/crowpanel/build" -D SDKCONFIG="$root/target/crowpanel/sdkconfig" build
