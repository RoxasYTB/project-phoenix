#!/bin/sh
set -eu
case "${PHX_QA_REAL:-}" in 1) echo "private-demo: PHX_QA_REAL=1 is refused, private instances use demo data only" >&2; exit 1 ;; esac
case "${PHOENIX_MOCK:-1}" in 1) ;; *) echo "private-demo: PHOENIX_MOCK must be 1" >&2; exit 1 ;; esac
BIN=${PHX_BIN:-$HOME/discord-phoenix/int-bin}
id=${1:-$$}
base="$XDG_RUNTIME_DIR/discord-phoenix-automation/private"
run="$base/$id"
mkdir -p -m 700 "$base" "$run" "$run/config"
d=$(( 200 + ($$ % 600) ))
while [ -e "/tmp/.X$d-lock" ]; do d=$((d + 1)); done
Xvfb ":$d" -screen 0 1600x1000x24 -nolisten tcp >"$run/xvfb.log" 2>&1 &
xvfb=$!
until xdpyinfo -display ":$d" >/dev/null 2>&1; do
  kill -0 "$xvfb" 2>/dev/null || { echo "private-demo: Xvfb :$d did not start" >&2; exit 1; }
  sleep 0.2
done
sock="$run/demo.sock"
env -u WAYLAND_DISPLAY -u DISPLAY -u PHX_QA_REAL DISPLAY=":$d" \
  PHOENIX_MOCK=1 PHOENIX_MULTI_INSTANCE=1 PHX_AGENT=1 PHX_AUTOMATION=1 PHX_DEV=1 \
  PHOENIX_CONFIG_DIR="$run/config" PHX_AUTOMATION_ADDR="$sock" PHX_AUTOMATION_NAME="private-$id" \
  setsid phoenix-nice "$BIN/automation_host" >"$run/host.log" 2>&1 </dev/null &
host=$!
n=0
until [ -S "$sock" ]; do
  n=$((n + 1))
  if [ "$n" -ge "$(( ${PHX_DEMO_WAIT:-180} * 5 ))" ] || ! kill -0 "$host" 2>/dev/null; then
    echo "private-demo: host did not start, see $run/host.log" >&2
    kill "$host" "$xvfb" 2>/dev/null || true
    exit 1
  fi
  sleep 0.2
done
printf '%s %s\n' "$host" "$xvfb" >"$run/pids"
cat >"$run/stop.sh" <<STOP
#!/bin/sh
kill $host $xvfb 2>/dev/null
rm -rf "$run"
STOP
chmod 700 "$run/stop.sh"
echo "PHX_MCP_TARGET=$sock"
echo "stop: $run/stop.sh"
